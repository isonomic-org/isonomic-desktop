// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dictionary's dialogs: one entry (its word and how it sounds), to add or
//! to edit, and Paste many, which shows what it read for review before
//! anything is saved.

use std::rc::Rc;

use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::dialog::DialogFooter;
use ui::component::form::{field, Form};
use ui::component::input::{Input, InputState, Textarea, TextareaState};
use ui::component::{Disableable as _, WindowExt as _};
use ui::{
    div, App, AppContext as _, Entity, Focusable as _, InteractiveElement as _, ParentElement as _,
    SharedString, TestSupportExt as _, WeakEntity, Window,
};

use super::super::dictionary::{self, Entry};
use super::super::dictionary_ops::imported_words;
use super::super::{ids, Settings};
use crate::dialog_keys::{DialogKeys, Enter};

pub const PAGE: &str = "dictionary";

/// The entry dialog's id.
pub fn entry_id() -> SharedString {
    ids::control(PAGE, "entry-dialog")
}

/// Paste many's id.
pub fn paste_id() -> SharedString {
    ids::control(PAGE, "paste-dialog")
}

struct EntryFields {
    word: Entity<InputState>,
    sounds: Entity<InputState>,
    refused: Option<&'static str>,
}

/// Add an entry, or edit `was`.
pub fn open_entry(
    view: WeakEntity<Settings>,
    was: Option<Entry>,
    window: &mut Window,
    cx: &mut App,
) {
    let word = cx.new(|cx| InputState::new(window, cx).placeholder("Word"));
    let sounds = cx.new(|cx| InputState::new(window, cx).placeholder("Optional"));
    if let Some(was) = &was {
        word.update(cx, |input, cx| {
            input.set_value(was.word.clone(), window, cx)
        });
        sounds.update(cx, |input, cx| {
            input.set_value(was.sounds_like.clone(), window, cx)
        });
    }
    let start = word.focus_handle(cx);
    let form = cx.new(|_| EntryFields {
        word,
        sounds,
        refused: None,
    });
    let title = if was.is_some() {
        "Edit word"
    } else {
        "Add a word"
    };
    let was = was.map(|entry| entry.word);
    let id = entry_id();
    let keys = DialogKeys::new(cx);
    let drawn = keys.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let state = form.read(cx);
        let fields = Form::vertical()
            .child(field().label("Word").child(Input::new(&state.word)))
            .child(
                field()
                    .label("Sounds like")
                    .description("How the word is said, in plain letters.")
                    .child(Input::new(&state.sounds)),
            );
        let refused = state.refused.map(|why| {
            div()
                .id(ids::part(&id, "refused"))
                .test_support()
                .child(Alert::error("refused", why))
        });
        let (save, view, was) = (form.clone(), view.clone(), was.clone());
        let put = Rc::new(move |window: &mut Window, cx: &mut App| {
            let state = save.read(cx);
            let entry = Entry::new(&state.word.read(cx).value(), &state.sounds.read(cx).value());
            let was = was.clone();
            let put = view
                .update(cx, |view, cx| view.put_word(was, entry, cx))
                .unwrap_or(Ok(()));
            match put {
                Ok(()) => window.close_dialog(cx),
                Err(why) => save.update(cx, |form, cx| {
                    form.refused = Some(why);
                    cx.notify();
                }),
            }
        });
        let enter = put.clone();
        drawn.dress(
            dialog.title(title).centered(),
            div()
                .id(id.clone())
                .test_support()
                .child(fields)
                .children(refused),
            DialogFooter::new()
                .child(
                    Button::new(ids::part(&id, "cancel"))
                        .label("Cancel")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(
                    Button::new(ids::part(&id, "save"))
                        .primary()
                        .label("Save")
                        .on_click(move |_, window, cx| put(window, cx)),
                ),
            Enter::Does(enter),
            cx,
        )
    });
    keys.start(Some(&start), window, cx);
}

struct PasteFields {
    text: Entity<TextareaState>,
    /// What was read, once Review was pressed.
    review: Option<Vec<Entry>>,
}

/// Paste many: one entry per line, reviewed before saving.
pub fn open_paste(view: WeakEntity<Settings>, window: &mut Window, cx: &mut App) {
    let text = cx.new(|cx| TextareaState::new(window, cx).rows(8));
    let start = text.focus_handle(cx);
    let form = cx.new(|_| PasteFields { text, review: None });
    let id = paste_id();
    let keys = DialogKeys::new(cx);
    let drawn = keys.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        let (at, typing) = match form.read(cx) {
            PasteFields { text, review: None } => ("paste", Some(text.focus_handle(cx))),
            _ => ("review", None),
        };
        drawn.follow(at, typing.as_ref(), window, cx);
        let state = form.read(cx);
        let body = match &state.review {
            None => div().id(id.clone()).test_support().child(
                Form::vertical().child(
                    field()
                        .label("One per line")
                        .description(format!(
                            "A word, or a word{}how it sounds.",
                            dictionary::SOUNDS_LIKE
                        ))
                        .child(Textarea::new(&state.text)),
                ),
            ),
            Some(found) => {
                let said = match found.len() {
                    0 => "No words found. Go back and paste one per line.".to_string(),
                    1 => "1 word found:".to_string(),
                    n => format!("{n} words found:"),
                };
                div()
                    .id(id.clone())
                    .test_support()
                    .child(
                        div()
                            .id(ids::part(&id, "review"))
                            .test_support()
                            .child(said),
                    )
                    .children(found.iter().take(50).map(|entry| div().child(entry.line())))
                    .children(
                        (found.len() > 50)
                            .then(|| div().child(format!("and {} more", found.len() - 50))),
                    )
            }
        };
        let reviewing = state.review.clone();
        let (step, view) = (form.clone(), view.clone());
        let back = form.clone();
        let mut footer = DialogFooter::new().child(
            Button::new(ids::part(&id, "cancel"))
                .label("Cancel")
                .on_click(|_, window, cx| window.close_dialog(cx)),
        );
        if reviewing.is_some() {
            footer = footer.child(Button::new(ids::part(&id, "back")).label("Back").on_click(
                move |_, _, cx| {
                    back.update(cx, |form, cx| {
                        form.review = None;
                        cx.notify();
                    })
                },
            ));
        }
        let empty = reviewing.as_ref().is_some_and(Vec::is_empty);
        let label = match &reviewing {
            None => "Review".to_string(),
            Some(found) if found.len() == 1 => "Add 1 word".to_string(),
            Some(found) => format!("Add {} words", found.len()),
        };
        let step = Rc::new(move |window: &mut Window, cx: &mut App| {
            let review = step.read(cx).review.clone();
            match review {
                None => {
                    step.update(cx, |form, cx| {
                        let text = form.text.read(cx).value();
                        form.review = Some(dictionary::parse_many(&text));
                        cx.notify();
                    });
                }
                Some(found) => {
                    let _ = view.update(cx, |view, cx| {
                        let merged = view.add_words(found, cx);
                        view.dictionary.said = Some(imported_words(merged));
                        cx.notify();
                    });
                    window.close_dialog(cx);
                }
            }
        });
        let enter = if empty {
            Enter::Stays
        } else {
            Enter::Does(step.clone())
        };
        footer = footer.child(
            Button::new(ids::part(&id, "confirm"))
                .primary()
                .label(label)
                .disabled(empty)
                .on_click(move |_, window, cx| step(window, cx)),
        );
        let dialog = dialog.title("Paste many words").centered();
        drawn.dress(dialog, body, footer, enter, cx)
    });
    keys.start(Some(&start), window, cx);
}
