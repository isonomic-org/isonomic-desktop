// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Account's dialogs. Each opens over Settings and draws, frame by frame,
//! where its flow stands in the view (`data_account`), so the flow can be
//! driven and checked without a person. A restore hands over to the kit's
//! save step in the same dialog. When a flow ends the dialog says how it
//! went and offers Close.
//!
//! This file holds the opening, the recovery kit's save and restore; the
//! sign-in dialogs are in `sign_in`.

use ui::base::{h_flex, v_flex};
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::checkbox::Checkbox;
use ui::component::dialog::DialogFooter;
use ui::component::input::{Textarea, TextareaState};
use ui::component::{Disableable as _, WindowExt as _};
use ui::{
    div, AnyElement, App, AppContext as _, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, Styled as _, TestSupportExt as _, WeakEntity,
    Window,
};

use super::super::account_port::SignInWith;
use super::super::data::Loaded;
use super::super::data_account::AccountData;
use super::super::only_here::{OnlyHere, Stands};
use super::super::{ids, Settings};
use super::sign_in;
use crate::dialog_keys::{DialogKeys, Enter};

/// Which dialog to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Which {
    Kit,
    Restore,
    Email,
    Wallet,
    SignOut,
    Close,
    /// Remove the computer with this id from the account.
    Remove(String),
}

impl Which {
    /// The dialog's id: `settings.account.kit-dialog`.
    pub fn id(&self) -> SharedString {
        match self {
            Self::Kit => ids::control("account", "kit-dialog"),
            Self::Restore => ids::control("account", "restore-dialog"),
            Self::Email => ids::control("account", "email-dialog"),
            Self::Wallet => ids::control("account", "wallet-dialog"),
            Self::SignOut => ids::control("account", "sign-out-dialog"),
            Self::Close => ids::control("account", "close-dialog"),
            Self::Remove(_) => ids::control("devices", "remove-dialog"),
        }
    }
}

/// Start the flow `which` on Settings, `view`, and open its dialog.
pub fn open(view: WeakEntity<Settings>, which: Which, window: &mut Window, cx: &mut App) {
    let Some(settings) = view.upgrade() else {
        return;
    };
    settings.update(cx, |settings, cx| match &which {
        Which::Kit => settings.save_kit(cx),
        Which::Restore => settings.start_restore(cx),
        // Signed in, the email step adds one to the account.
        Which::Email if settings.account().signed_in().is_some() => settings.start_adding_email(cx),
        Which::Email => settings.ask_to_sign_in(SignInWith::Email, cx),
        Which::Wallet => settings.ask_to_sign_in(SignInWith::Wallet, cx),
        Which::SignOut => settings.start_sign_out(cx),
        Which::Close | Which::Remove(_) => {}
    });
    let words = cx.new(|cx| {
        TextareaState::new(window, cx).placeholder("The 24 words from your recovery kit, in order")
    });
    let parts = sign_in::Parts::new(&view, &which, window, cx);
    let id = which.id();
    let keys = DialogKeys::new(cx);
    let drawn = keys.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        let Some(settings) = view.upgrade() else {
            return dialog;
        };
        let data = settings.read(cx).account().clone();
        let words_shown = settings.read(cx).kit_words().map(<[String]>::to_vec);
        let no_engine = !settings.read(cx).has_engine();
        // A restore that worked moves on to saving the new kit.
        let showing = match (&which, &data.kit) {
            (Which::Restore, _) if data.restored => Which::Kit,
            (Which::Restore, Some(_)) if data.restore.is_none() => Which::Kit,
            _ => which.clone(),
        };
        // The old words are not kept once the restore is done.
        if data.restored && !words.read(cx).value().is_empty() {
            words.update(cx, |field, cx| field.set_value("", window, cx));
        }
        // While the words are on show, and while a restore is under way,
        // the dialog's own buttons are the only way out.
        let locked = match &showing {
            Which::Kit => data
                .kit
                .as_ref()
                .is_some_and(|flow| flow.kit.ready().is_some()),
            Which::Restore => data.restore.as_ref().is_some_and(|flow| flow.busy),
            // What the person agreed to is on its way.
            Which::Email | Which::Wallet => {
                let turning_off = |only: &OnlyHere| only.stands == Stands::TurningOff;
                data.only_here.as_ref().is_some_and(turning_off)
                    || data.email.as_ref().is_some_and(|flow| flow.checking)
            }
            _ => false,
        };
        let enter = match &showing {
            Which::Kit => Enter::Closes,
            Which::Restore if data.restore.is_some() => Enter::Stays,
            Which::Restore => Enter::Closes,
            other => parts.enter(other, &view, &data, cx),
        };
        let (step, field) = match &showing {
            Which::Kit => (kit_step(&data), None),
            Which::Restore if data.restore.is_some() => ("words", Some(words.focus_handle(cx))),
            Which::Restore => ("closed", None),
            other => parts.step(other, &data, cx),
        };
        drawn.follow(step, field.as_ref(), window, cx);
        let (title, body, footer) = match &showing {
            Which::Kit => kit(&view, &data, words_shown, no_engine),
            Which::Restore => restore(&view, &data, &words, cx),
            other => sign_in::body(other, &view, &data, &parts, cx),
        };
        let released = view.clone();
        let dialog = dialog
            .title(title)
            .centered()
            .keyboard(!locked)
            .overlay_closable(!locked)
            .close_button(!locked)
            .on_close(move |_, _, cx| {
                let _ = released.update(cx, |v, cx| v.release_account_dialogs(cx));
            });
        let body = div().id(id.clone()).test_support().w_full().child(body);
        drawn.dress(dialog, body, footer, enter, cx)
    });
    keys.start(None, window, cx);
}

/// What a dialog shows: its title, its body and its buttons.
pub type Shown = (SharedString, AnyElement, DialogFooter);

/// A button on a dialog, named under its dialog's id.
pub fn action(
    dialog: &SharedString,
    name: &str,
    label: impl Into<SharedString>,
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    Button::new(ids::part(dialog, name))
        .label(label.into())
        .on_click(move |_, window, cx| act(window, cx))
}

/// Run `act` on Settings, from a dialog's button.
pub fn on(
    view: &WeakEntity<Settings>,
    act: impl Fn(&mut Settings, &mut ui::Context<Settings>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let view = view.clone();
    move |_, cx| {
        let _ = view.update(cx, |view, cx| act(view, cx));
    }
}

/// The footer of a dialog whose flow has ended: Close.
pub fn closing(view: &WeakEntity<Settings>, dialog: &SharedString) -> DialogFooter {
    DialogFooter::new().child(action(dialog, "close", "Close", leave(view)))
}

/// Close the dialog, and end its flow with it.
pub fn leave(view: &WeakEntity<Settings>) -> impl Fn(&mut Window, &mut App) + 'static {
    let view = view.clone();
    move |window, cx| {
        window.close_dialog(cx);
        let _ = view.update(cx, |v, cx| v.release_account_dialogs(cx));
    }
}

/// A line, findable under `id`.
pub fn line(id: SharedString, text: impl Into<SharedString>) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .child(text.into())
        .into_any_element()
}

/// The step the kit's dialog is at.
fn kit_step(data: &AccountData) -> &'static str {
    match &data.kit {
        None => "kit-saved",
        Some(flow) if flow.leaving => "kit-leaving",
        Some(flow) => match &flow.kit {
            Loaded::Ready(_) => "kit-words",
            Loaded::Failed(_) => "kit-refused",
            _ => "kit-making",
        },
    }
}

fn kit(
    view: &WeakEntity<Settings>,
    data: &AccountData,
    words: Option<Vec<String>>,
    no_engine: bool,
) -> Shown {
    let id = Which::Kit.id();
    let title: SharedString = "Your recovery kit".into();
    let Some(flow) = &data.kit else {
        // No kit is being made: either Done was pressed, or there is no
        // engine to make one.
        let body = if no_engine {
            line(
                ids::part(&id, "no-engine"),
                "Making a recovery kit needs the engine. Nothing was saved.",
            )
        } else {
            line(ids::part(&id, "saved"), "Your recovery kit is saved.")
        };
        return (title, body, closing(view, &id));
    };
    let words = match (&flow.kit, words) {
        (Loaded::Ready(_), Some(words)) => words,
        (Loaded::Failed(why), _) => {
            let body = div()
                .id(ids::part(&id, "refused"))
                .test_support()
                .child(Alert::error("alert", why.clone()))
                .into_any_element();
            return (title, body, closing(view, &id));
        }
        _ => {
            let body = line(ids::part(&id, "making"), "Making your kit\u{2026}");
            return (title, body, closing(view, &id));
        }
    };
    if flow.leaving {
        let body = line(
            ids::part(&id, "leaving"),
            "Leave without saving? Your kit stays \u{201c}Not saved yet\u{201d} until you save one.",
        );
        let footer = DialogFooter::new()
            .child(action(
                &id,
                "stay",
                "Back to the kit",
                on(view, |v, cx| v.stay_on_kit(cx)),
            ))
            .child(action(&id, "leave", "Leave", {
                let view = view.clone();
                move |window, cx| {
                    let _ = view.update(cx, |v, cx| v.close_kit(cx));
                    window.close_dialog(cx);
                }
            }));
        return (title, body, footer);
    }
    let mut body = v_flex().gap_3().w_full();
    if let Some(note) = &flow.note {
        body = body.child(crate::settings::states::note("note", note.clone()));
    }
    body = body
        .child("Write these 24 words down, in order. They are shown once.")
        .child(
            div().id(ids::part(&id, "words")).test_support().child(
                h_flex().flex_wrap().gap_2().children(
                    words
                        .iter()
                        .enumerate()
                        .map(|(n, word)| div().w_32().child(format!("{}. {word}", n + 1))),
                ),
            ),
        )
        .child(action(
            &id,
            "file",
            "Save kit file\u{2026}",
            on(view, |v, cx| v.save_kit_file(cx)),
        ));
    match &flow.file {
        Some(Ok(at)) => {
            body = body.child(line(
                ids::part(&id, "file-saved"),
                format!("Saved to {at}."),
            ))
        }
        Some(Err(why)) => body = body.child(Alert::error("file-failed", why.clone())),
        None => {}
    }
    let ticked = flow.ticked;
    let tick = {
        let view = view.clone();
        Checkbox::new(ids::part(&id, "ticked"))
            .label("I wrote the words down and saved the file")
            .checked(ticked)
            .on_click(move |on, _, cx| {
                let _ = view.update(cx, |v, cx| v.tick_kit(*on, cx));
            })
    };
    body = body.child(tick);
    if let Some(why) = &flow.refused {
        body = body.child(Alert::error("refused", why.clone()));
    }
    let footer = DialogFooter::new()
        .child(
            action(&id, "cancel", "Close", on(view, |v, cx| v.close_kit(cx)))
                .disabled(flow.finishing),
        )
        .child(
            action(&id, "done", "Done", on(view, |v, cx| v.finish_kit(cx)))
                .primary()
                .disabled(!ticked || flow.finishing),
        );
    (title, body.into_any_element(), footer)
}

fn restore(
    view: &WeakEntity<Settings>,
    data: &AccountData,
    words: &Entity<TextareaState>,
    cx: &App,
) -> Shown {
    let id = Which::Restore.id();
    let title: SharedString = "Bring your account to this computer".into();
    let Some(flow) = &data.restore else {
        let body = line(ids::part(&id, "closed"), "Nothing was changed.");
        return (title, body, closing(view, &id));
    };
    let mut body = v_flex().gap_3().w_full().child(action(
        &id,
        "file",
        "Open kit file\u{2026}",
        on(view, |v, cx| v.choose_restore_file(cx)),
    ));
    if let Some((name, _)) = &flow.file {
        body = body.child(line(ids::part(&id, "file-name"), name.clone()));
    }
    body = body.child(Textarea::new(words).h_32());
    if let Some(problem) = &flow.problem {
        body = body.child(
            div()
                .id(ids::part(&id, "problem"))
                .test_support()
                .child(problem.clone()),
        );
    }
    if flow.confirming {
        body = body.child(line(
            ids::part(&id, "replace-unused"),
            "This computer\u{2019}s unused ID will be set aside. If it already has apps, chats \
             or files, the engine says so and nothing changes.",
        ));
    }
    if let Some(why) = &flow.refused {
        body = body.child(
            div()
                .id(ids::part(&id, "refused"))
                .test_support()
                .child(Alert::error("alert", why.clone())),
        );
    }
    let _ = cx;
    let words = words.clone();
    let label = if flow.confirming {
        "Set aside and restore"
    } else {
        "Restore"
    };
    let footer = DialogFooter::new()
        .child(action(&id, "cancel", "Cancel", leave(view)).disabled(flow.busy))
        .child(
            action(&id, "restore", label, {
                let view = view.clone();
                move |_, cx| {
                    // Read when pressed; the words are never kept elsewhere.
                    let typed = words.read(cx).value().to_string();
                    let _ = view.update(cx, |v, cx| v.restore_kit(&typed, cx));
                }
            })
            .primary()
            .disabled(flow.busy),
        );
    (title, body.into_any_element(), footer)
}
