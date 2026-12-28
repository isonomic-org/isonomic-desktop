// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Models, Available: the catalogue's models not on this computer, with a
//! search and a tag filter. Each says whether it suits this computer and
//! why, in the engine's words (`fit_reason`), and downloads with progress
//! and Cancel. A failed download keeps the engine's reason on its row,
//! with Retry. A model whose licence limits its use says what it limits
//! before it downloads, and downloads only once the person goes on.

use std::rc::Rc;

use isonomic_proto::models::CatalogueEntry;
use ui::assets::IconName;
use ui::base::h_flex;
use ui::component::button::Button;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::{Disableable as _, Sizable as _};
use ui::extra::common::Tone;
use ui::extra::explained_tooltip::ExplainedTooltip;
use ui::{IntoElement, ParentElement as _, SharedString, Styled as _};

use super::super::dialogs::confirm;
use super::super::listing;
use super::super::{ids, states};
use super::models::{downloading, line, not_listed, row_id, tile, LOAD, PAGE};
use super::PageInputs;

/// The tag filter's word for every tag.
pub const EVERY_TAG: &str = "All";

pub fn items(inputs: &PageInputs) -> Vec<SettingItem> {
    let id = ids::section(PAGE, "Available");
    if let Some(item) = not_listed(
        id.clone(),
        ("Models", "Available"),
        &inputs.models.catalogue,
        inputs,
        LOAD,
    ) {
        return vec![item];
    }
    let mut items = vec![search(inputs), filter(inputs)];
    let models = inputs.models.available().unwrap_or_default();
    if models.is_empty() {
        let narrowed = !inputs.models.search.trim().is_empty() || !inputs.models.tag.is_empty();
        let (title, body) = if narrowed {
            (
                "No models found",
                "Try other words, or show every kind of model.",
            )
        } else {
            (
                "Nothing to download",
                "Every model in the list is already installed.",
            )
        };
        items.push(SettingItem::render(move |_, _, _| {
            states::findable(
                id.clone(),
                states::empty(ids::part(&id, "empty"), IconName::Model, title, body, None),
            )
        }));
    }
    for (ix, entry) in models.into_iter().enumerate() {
        items.push(row(ix == 0, entry, inputs));
    }
    items.push(states::later(
        ids::control(PAGE, "works-but-slow"),
        "Works, but slow",
        "Comes in a later version.",
    ));
    items.push(states::later(
        ids::control(PAGE, "import-model-file"),
        "Import a model file I already have",
        "Comes in a later version.",
    ));
    items
}

fn search(inputs: &PageInputs) -> SettingItem {
    let (now, view) = (inputs.models.search.clone(), inputs.view.clone());
    SettingItem::new(
        "Search models",
        SettingField::input(
            move |_| SharedString::from(now.clone()),
            move |typed: SharedString, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.filter_models(Some(typed.to_string()), None);
                    cx.notify();
                });
            },
        ),
    )
    .keywords(["Available", "Download", "Models"])
}

fn filter(inputs: &PageInputs) -> SettingItem {
    let mut options = vec![(SharedString::from(""), SharedString::from(EVERY_TAG))];
    for tag in inputs.models.tags() {
        options.push((tag.clone().into(), tag.into()));
    }
    let (now, view) = (inputs.models.tag.clone(), inputs.view.clone());
    SettingItem::new(
        "Show",
        SettingField::dropdown(
            options,
            move |_| SharedString::from(now.clone()),
            move |tag: SharedString, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.filter_models(None, Some(tag.to_string()));
                    cx.notify();
                });
            },
        ),
    )
}

/// Recommended or not for this computer, with the engine's reason on
/// hover.
fn fit(entry: &CatalogueEntry, cx: &ui::App) -> impl IntoElement {
    let model = &entry.detail.info.id;
    let (word, tone) = if entry.fits {
        ("Recommended", Tone::Success)
    } else {
        ("Not recommended", Tone::Warning)
    };
    let badge = states::badge("fit", word, tone, cx);
    let tooltip = ExplainedTooltip::new("fit-why", badge, word);
    let tooltip = match entry.fit_reason.clone() {
        Some(reason) => tooltip.body(reason),
        None => tooltip,
    };
    states::findable(row_id("available", model, "fit"), tooltip)
}

fn row(first: bool, entry: &CatalogueEntry, inputs: &PageInputs) -> SettingItem {
    let model = entry.detail.info.id.clone();
    let name = entry.detail.info.name.clone();
    let following = inputs.models.downloads.contains_key(&model);
    let failed = inputs.models.download_failed.get(&model).cloned();
    let usable = !inputs.offline;
    let (view, data) = (inputs.view.clone(), inputs.models.clone());
    let limits = entry
        .facts
        .licence_terms
        .as_ref()
        .and_then(crate::workspace::licence::limits);
    let shown = entry.clone();
    let called = name.clone();
    let end = move |_: &mut ui::Window, cx: &mut ui::App| {
        let action = if following {
            downloading(&model, &data, view.clone()).into_any_element()
        } else {
            let (view, model) = (view.clone(), model.clone());
            let (limits, called) = (limits.clone(), called.clone());
            let label = if failed.is_some() {
                "Retry"
            } else {
                "Download"
            };
            Button::new(row_id("available", &model, "download"))
                .label(label)
                .small()
                .disabled(!usable)
                .on_click(move |_, window, cx| {
                    let (view, model) = (view.clone(), model.clone());
                    let download: states::Action = Rc::new(move |_, cx| {
                        let model = model.clone();
                        let _ = view.update(cx, |view, cx| view.download_model(model, cx));
                    });
                    match limits.clone() {
                        Some(limits) => confirm::open(
                            ids::control(PAGE, "licence-dialog"),
                            format!("Download {called}?"),
                            limits,
                            "Download",
                            download,
                            window,
                            cx,
                        ),
                        None => download(window, cx),
                    }
                })
                .into_any_element()
        };
        let row = h_flex()
            .gap_2()
            .items_center()
            .child(fit(&shown, cx))
            .child(action);
        let row = states::findable(row_id("available", &model, ""), row);
        if first {
            states::findable(ids::section(PAGE, "Available"), row).into_any_element()
        } else {
            row.into_any_element()
        }
    };
    let id = &entry.detail.info.id;
    let cancel_refused = inputs
        .models
        .cancel_failed
        .as_ref()
        .filter(|(model, _)| model == id)
        .map(|(_, why)| why.clone());
    let description = cancel_refused
        .or_else(|| inputs.models.download_failed.get(id).cloned())
        .unwrap_or_else(|| line(entry));
    listing::item(
        name,
        description,
        tile(),
        ["Available".into(), "Download".into()],
        end,
    )
}
