// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dictionary: the one list of custom words every listening app is to
//! read. The shared store those apps will read is not built yet (G17), so
//! the list is the window's own (`dictionary.words`) and moves to the
//! engine with the settings interface. It works now: add, edit, remove
//! with Undo, paste many, search, import and export.

use ui::assets::IconName;
use ui::component::alert::Alert;
use ui::component::button::Button;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::{Disableable as _, Sizable as _};
use ui::{IntoElement as _, ParentElement as _, SharedString, Styled as _};

use super::super::dialogs::dictionary as dialogs;
use super::super::dictionary::{self, Entry};
use super::super::{ids, states};
use super::PageInputs;

pub const PAGE: &str = "dictionary";

/// Said under the page until an app listens.
pub const NOTE: &str = "Apps that listen use this list once they ship.";

/// The control first on the page, for tests.
pub const FIRST: &str = "count";

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let tag = |item: SettingItem, title: &str| item.keywords([title, "Dictionary"]);
    let items = match title {
        "Words" => words(inputs),
        "Suggestions" => vec![tag(
            super::general::switch(
                &inputs.model,
                "Suggest words from my corrections",
                "Saved now. Nothing is suggested until an app that listens ships.",
                dictionary::SUGGEST,
                false,
            ),
            "Suggest words from my corrections",
        )],
        "Import and export" => vec![tag(import_export(inputs), "Import and export")],
        "Notes" => vec![tag(
            SettingItem::render(|_, _, _| {
                states::findable(ids::control(PAGE, "note"), states::note("note", NOTE))
            }),
            "Notes",
        )],
        _ => return None,
    };
    Some(items)
}

fn button(
    id: SharedString,
    label: &'static str,
    act: impl Fn(&mut ui::Window, &mut ui::App) + 'static,
) -> Button {
    Button::new(id)
        .label(label)
        .small()
        .on_click(move |_, window, cx| act(window, cx))
}

fn words(inputs: &PageInputs) -> Vec<SettingItem> {
    let state = &inputs.dictionary;
    let list = &state.words;
    let count = dictionary::count_words(list.len());
    let (add_view, paste_view) = (inputs.view.clone(), inputs.view.clone());
    // Until the kept list is read a change would replace it.
    let waiting = !state.loaded;
    let actions = SettingField::render(move |_, _, _| {
        let (add_view, paste_view) = (add_view.clone(), paste_view.clone());
        ui::base::h_flex()
            .gap_2()
            .child(
                button(
                    ids::control(PAGE, "add"),
                    "Add a word",
                    move |window, cx| dialogs::open_entry(add_view.clone(), None, window, cx),
                )
                .disabled(waiting),
            )
            .child(
                button(
                    ids::control(PAGE, "paste"),
                    "Paste many",
                    move |window, cx| dialogs::open_paste(paste_view.clone(), window, cx),
                )
                .disabled(waiting),
            )
    });
    let mut items = vec![
        SettingItem::new(
            "Custom words",
            SettingField::render(move |_, _, _| {
                states::findable(ids::control(PAGE, FIRST), count.clone())
            }),
        )
        .description("One list for every app that listens.")
        .keywords(["Custom words", "Dictionary"]),
        SettingItem::new("Add words", actions).keywords(["Add a word", "Paste many", "Dictionary"]),
    ];
    if let Some((_, entry)) = &state.removed {
        let view = inputs.view.clone();
        let said = format!("\u{201c}{}\u{201d} was removed.", entry.word);
        items.push(SettingItem::render(move |_, _, _| {
            let view = view.clone();
            ui::base::h_flex()
                .w_full()
                .gap_2()
                .child(Alert::info("removed", said.clone()))
                .child(button(ids::control(PAGE, "undo"), "Undo", move |_, cx| {
                    let _ = view.update(cx, |view, cx| view.undo_remove_word(cx));
                }))
        }));
    }
    if waiting {
        let id = ids::control(PAGE, "list");
        items.push(SettingItem::render(move |_, _, _| {
            states::loading(id.clone(), "Custom words")
        }));
        return items;
    }
    if list.is_empty() {
        let id = ids::control(PAGE, "list");
        items.push(SettingItem::render(move |_, _, _| {
            states::empty(
                id.clone(),
                IconName::Book,
                "No words yet",
                "Add names and words apps that listen should know.",
                None,
            )
        }));
        return items;
    }
    let (now, view) = (state.search.clone(), inputs.view.clone());
    items.push(
        SettingItem::new(
            "Search words",
            SettingField::input(
                move |_| SharedString::from(now.clone()),
                move |typed: SharedString, cx| {
                    let _ =
                        view.update(cx, |view, cx| view.search_dictionary(typed.to_string(), cx));
                },
            ),
        )
        .keywords(["Search words", "Dictionary"]),
    );
    let shown = dictionary::matching(list, &state.search);
    if shown.is_empty() {
        let id = ids::control(PAGE, "list");
        items.push(SettingItem::render(move |_, _, _| {
            states::empty(
                id.clone(),
                IconName::Search,
                "No match",
                "Try other words.",
                None,
            )
        }));
    }
    for (shown_ix, (place, entry)) in shown.into_iter().enumerate() {
        items.push(row(place, entry, shown_ix == 0, inputs));
    }
    items
}

/// One entry: its word, how it sounds, Edit and Remove.
/// Its id is by its place in the list: two words can read the same in an
/// id's letters ("C++", "C#").
fn row(place: usize, entry: &Entry, first: bool, inputs: &PageInputs) -> SettingItem {
    let id = ids::control(PAGE, &format!("word-{place}"));
    let (edit_view, remove_view) = (inputs.view.clone(), inputs.view.clone());
    let (edited, removed) = (entry.clone(), entry.word.clone());
    let field = SettingField::render(move |_, _, _| {
        let (edit_view, remove_view) = (edit_view.clone(), remove_view.clone());
        let (edited, removed) = (edited.clone(), removed.clone());
        let actions = ui::base::h_flex()
            .gap_2()
            .child(button(ids::part(&id, "edit"), "Edit", move |window, cx| {
                dialogs::open_entry(edit_view.clone(), Some(edited.clone()), window, cx)
            }))
            .child(button(ids::part(&id, "remove"), "Remove", move |_, cx| {
                let _ = remove_view.update(cx, |view, cx| view.remove_word(&removed, cx));
            }));
        let shown = states::findable(id.clone(), actions);
        if first {
            states::findable(ids::control(PAGE, "list"), shown).into_any_element()
        } else {
            shown.into_any_element()
        }
    });
    let mut item = SettingItem::new(SharedString::from(entry.word.clone()), field);
    if !entry.sounds_like.is_empty() {
        item = item.description(format!("Sounds like \u{201c}{}\u{201d}", entry.sounds_like));
    }
    item.keywords([entry.word.as_str(), "Dictionary"])
}

fn import_export(inputs: &PageInputs) -> SettingItem {
    let (import, export) = (inputs.view.clone(), inputs.view.clone());
    let busy = inputs.dictionary.busy || !inputs.dictionary.loaded;
    let said = inputs.dictionary.said.clone();
    let field = SettingField::render(move |_, _, _| {
        let (import, export) = (import.clone(), export.clone());
        let buttons = ui::base::h_flex()
            .gap_2()
            .child(
                button(
                    ids::control(PAGE, "import"),
                    "Import\u{2026}",
                    move |_, cx| {
                        let _ = import.update(cx, |view, cx| view.import_words(cx));
                    },
                )
                .disabled(busy),
            )
            .child(
                button(
                    ids::control(PAGE, "export"),
                    "Export\u{2026}",
                    move |_, cx| {
                        let _ = export.update(cx, |view, cx| view.export_words(cx));
                    },
                )
                .disabled(busy),
            );
        ui::base::v_flex()
            .items_end()
            .gap_2()
            .child(buttons)
            .children(
                said.clone()
                    .map(|said| states::findable(ids::control(PAGE, "import-export.said"), said)),
            )
    });
    SettingItem::new("Import or export the list", field)
        .description("A plain text file, one word per line.")
}
