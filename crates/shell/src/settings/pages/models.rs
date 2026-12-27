// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Models: what is installed, what can be downloaded, the providers (in
//! `providers`), the defaults and what stays on this computer. Everything
//! comes from the engine through the SDK's client: `models.catalogue`,
//! `download`, `download_cancel`, `remove` and `system.profile`. Where the
//! SDK has no call yet the row says "Not available yet" and names the gap.

use std::rc::Rc;
use ui::assets::IconName;

use isonomic_proto::models::{CatalogueEntry, ModelState};
use ui::base::h_flex;
use ui::component::button::Button;
use ui::component::progress::Progress;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::spinner::Spinner;
use ui::component::switch::Switch;
use ui::component::{Disableable as _, Sizable as _};
use ui::extra::common::Tone;
use ui::{
    div, tokens, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, TestSupportExt as _,
};

use super::super::data::{Loaded, ModelsData};
use super::super::dialogs::confirm;
use super::super::listing::{self, Choice, Tile};
use super::super::{engine::NEEDS_UPDATE, ids, nav, states};
use super::{slug, PageInputs};
use crate::workspace::engine::OLDER_ENGINE;

pub const PAGE: &str = "models";
/// The first row of "On this computer", the card above the tabs.
pub const FIRST: &str = "unload-idle";

/// Read everything the page shows again.
pub const LOAD: Retry = |view, cx| view.load_models(cx);

/// The card above the tabs: how models use this computer.
pub const ON_THIS_COMPUTER: &str = "On this computer";

/// Said where the engine cannot keep model defaults yet (G8).
const NO_DEFAULTS: &str = "This needs an engine update: the engine picks the default model today.";

/// The id of a model's row on `list` (`installed`, `available`), or of a
/// part of it when `part` is not empty.
pub fn row_id(list: &str, model: &str, part: &str) -> SharedString {
    let row = ids::control(PAGE, &format!("{list}.{}", slug(model)));
    if part.is_empty() {
        row
    } else {
        ids::part(&row, part)
    }
}

/// A size in words: `4.2 GB`.
pub fn size_words(bytes: u64) -> String {
    const GB: f64 = 1_000_000_000.0;
    const MB: f64 = 1_000_000.0;
    let bytes = bytes as f64;
    if bytes >= GB {
        format!("{:.1} GB", bytes / GB)
    } else {
        format!("{:.0} MB", (bytes / MB).max(1.0))
    }
}

/// A model's state in a word, and how it reads at a glance.
pub fn state_word(state: ModelState) -> (&'static str, Tone) {
    match state {
        ModelState::Ready => ("Ready", Tone::Success),
        ModelState::Stopped => ("Idle", Tone::Neutral),
        ModelState::Starting => ("Loading", Tone::Info),
        ModelState::Downloading => ("Downloading", Tone::Info),
        ModelState::Degraded => ("Degraded", Tone::Danger),
        ModelState::NotInstalled => ("Not installed", Tone::Neutral),
        _ => ("Unknown", Tone::Neutral),
    }
}

/// What a catalogue entry says about itself in one line.
pub fn about(entry: &CatalogueEntry) -> String {
    let detail = &entry.detail;
    let mut parts = Vec::new();
    if let Some(about) = &entry.about {
        parts.push(about.clone());
    }
    if let Some(size) = detail.size_bytes {
        parts.push(size_words(size));
    }
    if let Some(license) = &detail.license {
        parts.push(license.clone());
    }
    if !detail.info.capabilities.is_empty() {
        parts.push(detail.info.capabilities.join(", "));
    }
    parts.join(" \u{b7} ")
}

/// A model's row line, as the design has it: what it is for and its size.
pub fn line(entry: &CatalogueEntry) -> String {
    let detail = &entry.detail;
    let uses = detail
        .info
        .capabilities
        .first()
        .map(|uses| capitalised(uses));
    let size = detail.size_bytes.map(size_words);
    let parts: Vec<String> = uses.into_iter().chain(size).collect();
    match parts.is_empty() {
        true => about(entry),
        false => parts.join(" \u{b7} "),
    }
}

/// A model's tile: its maker's first letter. Settings does not ask the
/// engine which makers granted their logo, and a logo is shown only then
/// (`crate::logos::maker`).
pub fn tile() -> Tile {
    Tile::logo(None)
}

/// The rows of the section `title`, or `None` when it is not Models'.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Installed" => installed(inputs),
        "Available" => super::models_available::items(inputs),
        "Providers" => super::providers::items(inputs),
        "Defaults" => defaults(),
        ON_THIS_COMPUTER => privacy(inputs),
        _ => return None,
    };
    Some(items)
}

/// Asks the engine again after a failure.
pub type Retry = fn(&mut super::super::Settings, &mut ui::Context<super::super::Settings>);

/// One block for a list that is not known yet: why there is none, its
/// placeholders, or the engine's words with Retry.
pub fn not_listed<T>(
    id: SharedString,
    (page, what): (&'static str, &'static str),
    loaded: &Loaded<T>,
    inputs: &PageInputs,
    retry: Retry,
) -> Option<SettingItem> {
    if inputs.engine.is_none() {
        return Some(
            states::not_available(id, what, "This window was opened without the engine.")
                .keywords([what, page]),
        );
    }
    if inputs.offline && loaded.ready().is_none() {
        return Some(states::unread_offline(id, what).keywords([what, page]));
    }
    let view = inputs.view.clone();
    let failed = match loaded {
        Loaded::Ready(_) => return None,
        Loaded::Failed(why) if !inputs.offline => Some(SharedString::from(why.clone())),
        _ => None,
    };
    Some(
        SettingItem::render(move |_, _, _| {
            let body = match &failed {
                Some(why) => {
                    let view = view.clone();
                    let retry: states::Action = Rc::new(move |_, cx| {
                        let _ = view.update(cx, retry);
                    });
                    states::failed(ids::part(&id, "error"), why.clone(), retry).into_any_element()
                }
                None => states::loading(ids::part(&id, "loading"), what).into_any_element(),
            };
            states::findable(id.clone(), body)
        })
        .keywords([what, page]),
    )
}

fn installed(inputs: &PageInputs) -> Vec<SettingItem> {
    let id = ids::section(PAGE, "Installed");
    if let Some(item) = not_listed(
        id.clone(),
        ("Models", "Installed"),
        &inputs.models.catalogue,
        inputs,
        LOAD,
    ) {
        return vec![item];
    }
    let models = inputs.models.installed().unwrap_or_default();
    if models.is_empty() {
        let selection = inputs.selection.clone();
        return vec![SettingItem::render(move |_, _, _| {
            let selection = selection.clone();
            states::findable(
                id.clone(),
                ui::base::v_flex()
                    .w_full()
                    .gap_2()
                    .child(states::empty(
                        ids::part(&id, "empty"),
                        IconName::Model,
                        "No models installed",
                        "Pick one in Available.",
                        None,
                    ))
                    .child(
                        Button::new(ids::control(PAGE, "installed.pick-one"))
                            .label("Open Available")
                            .small()
                            .on_click(move |_, _, cx| {
                                let page = nav::index(PAGE).unwrap_or_default();
                                selection
                                    .update(cx, |selection, cx| selection.select_tab(page, 1, cx));
                            }),
                    ),
            )
        })
        .keywords(["Installed", "Models"])];
    }
    models
        .into_iter()
        .enumerate()
        .map(|(ix, entry)| installed_row(ix == 0, entry, inputs))
        .collect()
}

fn installed_row(first: bool, entry: &CatalogueEntry, inputs: &PageInputs) -> SettingItem {
    let model = entry.detail.info.id.clone();
    let name = entry.detail.info.name.clone();
    let (word, tone) = state_word(entry.detail.state);
    let busy = inputs.models.removing.contains(&model);
    let usable = !inputs.offline;
    let view = inputs.view.clone();
    let shown = name.clone();
    let end = move |window: &mut ui::Window, cx: &mut ui::App| {
        let (view, model, shown) = (view.clone(), model.clone(), shown.clone());
        let remove: states::Action = {
            let shown = shown.clone();
            let model = model.clone();
            Rc::new(move |window, cx| {
                let (view, model) = (view.clone(), model.clone());
                confirm::open(
                    ids::control(PAGE, "remove-dialog"),
                    format!("Remove {shown}?"),
                    "Its file is deleted from this computer. You can download it again later.",
                    "Remove",
                    Rc::new(move |_, cx| {
                        let model = model.clone();
                        let _ = view.update(cx, |view, cx| view.remove_model(model, cx));
                    }),
                    window,
                    cx,
                );
            })
        };
        let choices = vec![
            // G8: no call keeps model defaults yet.
            Choice::new(SET_DEFAULT, Rc::new(|_, _| {}))
                .id(row_id("installed", &model, "default-for"))
                .disabled(true),
            Choice::new("Remove\u{2026}", remove)
                .id(row_id("installed", &model, "remove"))
                .disabled(busy || !usable)
                .destructive(),
        ];
        // While a removal runs, the library's spinner says so at the row's end.
        let removing = busy.then(|| {
            let id = row_id("installed", &model, "removing");
            states::findable(
                id.clone(),
                Spinner::new()
                    .small()
                    .loading_label(id, format!("Removing {shown}")),
            )
            .into_any_element()
        });
        states::row_end(
            Some(row_id("installed", &model, "")),
            first.then(|| ids::section(PAGE, "Installed")),
            removing.into_iter().chain([
                states::badge("state", word, tone, cx).into_any_element(),
                listing::more(
                    row_id("installed", &model, "more"),
                    format!("More for {shown}"),
                    choices,
                    window,
                    cx,
                ),
            ]),
        )
    };
    let failed = inputs
        .models
        .remove_failed
        .as_ref()
        .filter(|(id, _)| *id == entry.detail.info.id)
        .map(|(_, why)| why.clone());
    listing::item(
        name,
        failed.unwrap_or_else(|| line(entry)),
        tile(),
        ["Installed".into(), "Models".into()],
        end,
    )
}

/// The menu's word for making a model the default, which waits on the
/// engine (G8).
pub const SET_DEFAULT: &str = "Set as default (not available yet)";

/// A download under way: how far, and Cancel.
pub fn downloading(
    model: &str,
    data: &ModelsData,
    view: ui::WeakEntity<super::super::Settings>,
) -> impl IntoElement {
    let progress = data.downloads.get(model).copied().unwrap_or_default();
    let words = match progress.total {
        Some(total) => format!("{} of {}", size_words(progress.received), size_words(total)),
        None => size_words(progress.received),
    };
    let cancelling = data.cancelling.contains(model);
    let model = model.to_string();
    // In a narrow window Cancel goes under the numbers, not out of sight.
    h_flex()
        .flex_wrap()
        .justify_end()
        .gap_2()
        .items_center()
        .child(
            div().flex_1().min_w(tokens::download_bar_width()).child(
                Progress::new(row_id("available", &model, "progress"))
                    .value(progress.percent().unwrap_or(0.0)),
            ),
        )
        .child(SharedString::from(words))
        .child(
            Button::new(row_id("available", &model, "cancel"))
                .label("Cancel")
                .small()
                .loading(cancelling)
                .disabled(cancelling)
                .on_click(move |event, _, cx| {
                    // Cancel takes the place of Download, so the second
                    // press of a double click on Download lands here.
                    if event.click_count() > 1 {
                        return;
                    }
                    let model = model.clone();
                    let _ = view.update(cx, |view, cx| view.cancel_download(model, cx));
                }),
        )
}

fn defaults() -> Vec<SettingItem> {
    vec![
        // G8: model defaults on the wire (isonomic-sdk#108).
        states::not_available(
            ids::control(PAGE, "default-chat"),
            "Default chat model",
            NO_DEFAULTS,
        ),
        states::later(
            ids::control(PAGE, "defaults-per-task"),
            "Defaults for code, memory search and speech",
            "Comes in a later version.",
        ),
    ]
}

/// The engine keeps it. One that doesn't know the question has no such
/// setting yet.
fn only_this_device(inputs: &PageInputs) -> SettingItem {
    let id = ids::control(PAGE, "only-this-device");
    let title = "Only this device";
    let unread = |word: &'static str, why: SharedString| {
        let id = id.clone();
        let field =
            SettingField::render(move |_, _, _| div().id(id.clone()).test_support().child(word));
        SettingItem::new(title, field).description(why)
    };
    if inputs.engine.is_none() {
        return states::not_available(id, title, "This window was opened without the engine.");
    }
    let on = match &inputs.models.only_here {
        Loaded::Ready(on) => *on,
        _ if inputs.offline => return states::unread_offline(id, title),
        Loaded::Waiting => return unread("Checking\u{2026}", "The engine keeps this.".into()),
        Loaded::Failed(why) if why == NEEDS_UPDATE || why == OLDER_ENGINE => {
            return states::not_available(
                id,
                title,
                "This needs an engine update. Downloads and update checks would still work; they carry no content.",
            );
        }
        Loaded::Failed(why) => return unread(states::UNREAD, why.clone().into()),
    };
    let view = inputs.view.clone();
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        Switch::new(id.clone())
            .checked(on)
            .on_click(move |on, _, cx| {
                let _ = view.update(cx, |view, cx| view.set_only_here(*on, cx));
            })
    });
    let says = "Online models can\u{2019}t be used and signing in waits while this is on. \
                Downloads and update checks still work; they carry no content.";
    let says = match &inputs.models.only_here_failed {
        Some(why) => format!("{says} It could not be changed: {why}"),
        None => says.to_owned(),
    };
    SettingItem::new(title, field)
        .description(SharedString::from(says))
        .keywords([title, "Models"])
}

fn privacy(inputs: &PageInputs) -> Vec<SettingItem> {
    // The design has no "Only this device" control: signing in asks to turn
    // it off, and the row is kept only for the tests (`show_left_out`).
    let only_here = inputs.left_out.then(|| only_this_device(inputs));
    only_here
        .into_iter()
        .chain([
            // G8: idle unload (isonomic-sdk#108).
            states::not_available(
                ids::control(PAGE, "unload-idle"),
                "Unload idle models after",
                "This needs an engine update.",
            ),
            states::later(
                ids::control(PAGE, "keep-loaded"),
                "Keep a model loaded",
                "Comes in a later version.",
            ),
            hardware(inputs),
            states::later(
                ids::control(PAGE, "disk-space"),
                "Disk space models may use",
                "Comes in a later version.",
            ),
            // G8: no call reports or moves the models folder.
            states::not_available(
                ids::control(PAGE, "folder"),
                "Where models are stored",
                "This needs an engine update.",
            ),
        ])
        .collect()
}

/// This computer's hardware profile, as the engine reads it.
fn hardware(inputs: &PageInputs) -> SettingItem {
    let id = ids::control(PAGE, "hardware");
    let words = match (&inputs.engine, &inputs.models.profile) {
        (None, _) => states::NOT_AVAILABLE.to_string(),
        (_, Loaded::Waiting | Loaded::Failed(_)) if inputs.offline => {
            format!("{}. {}", states::UNREAD, states::UNREAD_OFFLINE)
        }
        (_, Loaded::Ready(profile)) => format!(
            "{} profile \u{b7} {} memory, {} free",
            capitalised(&profile.profile),
            memory_size(profile.total_memory_bytes),
            memory_size(profile.available_memory_bytes),
        ),
        (_, Loaded::Failed(why)) => why.clone(),
        (_, Loaded::Waiting) => "Reading\u{2026}".to_string(),
    };
    let field = SettingField::render(move |_, _, _| {
        states::findable(id.clone(), div().child(SharedString::from(words.clone())))
    });
    SettingItem::new("Hardware profile of this computer", field)
        .keywords(["Hardware", "Memory", "Models"])
}

pub(super) fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// An amount of memory in words. Memory is counted in powers of two, unlike
/// disks and downloads, so a computer sold with 16 GB reads "16 GB".
pub fn memory_size(bytes: u64) -> String {
    let words = format!("{:.1}", bytes as f64 / (1u64 << 30) as f64);
    format!("{} GB", words.strip_suffix(".0").unwrap_or(&words))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_in_words() {
        assert_eq!(size_words(4_200_000_000), "4.2 GB");
        assert_eq!(size_words(350_000_000), "350 MB");
        assert_eq!(size_words(10), "1 MB");
        assert_eq!(memory_size(16 << 30), "16 GB");
        assert_eq!(memory_size(3 << 29), "1.5 GB");
    }

    #[test]
    fn model_rows_have_one_part_per_model() {
        assert_eq!(
            row_id("installed", "local-3.2", "remove"),
            ids::part(&ids::control(PAGE, "installed.local-3-2"), "remove")
        );
    }
}
