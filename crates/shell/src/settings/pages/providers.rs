// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Models, Providers: the model providers connected, each with its state
//! and Remove; adding one ("Test and add": the engine checks the key
//! first); and where keys are kept. Through `models.providers`,
//! `provider_add` and `provider_remove`. The engine sends no event when
//! providers change, so the list is read again after each action.

use std::rc::Rc;

use isonomic_proto::providers::{ModelProvider, ProviderFormat, ProviderState};
use ui::base::h_flex;
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::setting::{SettingField, SettingItem};
use ui::component::{Disableable as _, Sizable as _};
use ui::extra::common::Tone;
use ui::{IntoElement, ParentElement as _, SharedString, Styled as _};

use super::super::dialogs::{add_provider, confirm};
use super::super::{ids, states};
use super::models::{not_listed, LOAD, PAGE};
use super::{slug, PageInputs};

/// What the page says about where keys are kept: only what the engine's
/// interface says, and no more.
pub const KEYS_NOTE: &str = "Keys are kept in this computer\u{2019}s key store, never in a file.";

/// The id of a provider's row, or of a part of it.
pub fn row_id(provider: &str, part: &str) -> SharedString {
    let row = ids::control(PAGE, &format!("providers.{}", slug(provider)));
    if part.is_empty() {
        row
    } else {
        ids::part(&row, part)
    }
}

pub fn items(inputs: &PageInputs) -> Vec<SettingItem> {
    let id = ids::control(PAGE, "providers");
    let mut items = Vec::new();
    match not_listed(
        id.clone(),
        ("Models", "Providers"),
        &inputs.models.providers,
        inputs,
        LOAD,
    ) {
        Some(item) => items.push(item),
        None => {
            let providers = inputs.models.providers.ready().cloned().unwrap_or_default();
            if providers.is_empty() {
                items.push(SettingItem::render(move |_, _, _| {
                    states::findable(
                        id.clone(),
                        states::empty(
                            ids::part(&id, "empty"),
                            "No providers",
                            "Add one to use models that run elsewhere.",
                            None,
                        ),
                    )
                }));
            }
            for (ix, provider) in providers.iter().enumerate() {
                items.push(row(ix == 0, provider, inputs));
            }
        }
    }
    items.push(add(inputs));
    items.push(keys_note());
    items.push(states::later(
        ids::control(PAGE, "inference-api"),
        "Isonomic Inference API",
        "Coming later.",
    ));
    items
}

fn state_word(provider: &ModelProvider) -> (&'static str, Tone) {
    match provider.state {
        ProviderState::Ready => ("Ready", Tone::Success),
        ProviderState::Failed => ("Failed", Tone::Danger),
        _ => ("Unknown", Tone::Neutral),
    }
}

fn row(first: bool, provider: &ModelProvider, inputs: &PageInputs) -> SettingItem {
    let id = provider.id.clone();
    let name = provider.name.clone();
    let (word, tone) = state_word(provider);
    let busy = inputs.models.removing.contains(&id);
    let usable = !inputs.offline;
    let view = inputs.view.clone();
    let shown = name.clone();
    let field = SettingField::render(move |_, window, cx| {
        let (view, id, shown) = (view.clone(), id.clone(), shown.clone());
        // G8: no call tests a provider that is already connected.
        let test = states::why(
            row_id(&id, "test-why"),
            Button::new(row_id(&id, "test"))
                .label("Test connection")
                .small()
                .ghost()
                .disabled(true),
            "Test connection",
            "This needs an engine update.",
            window,
            cx,
        );
        // G8: no call counts what was sent to a provider.
        let badge = states::badge(
            "sent",
            "Sent this month: not available yet",
            Tone::Neutral,
            cx,
        );
        let sent = states::why(
            row_id(&id, "sent-why"),
            badge,
            "Sent this month",
            "This needs an engine update.",
            window,
            cx,
        );
        let (row_of, sent_of) = (row_id(&id, ""), row_id(&id, "sent"));
        let remove = Button::new(row_id(&id, "remove"))
            .label("Remove")
            .small()
            .outline()
            .loading(busy)
            .disabled(busy || !usable)
            .on_click(move |_, window, cx| {
                let (view, id) = (view.clone(), id.clone());
                confirm::open(
                    ids::control(PAGE, "remove-provider-dialog"),
                    format!("Remove {shown}?"),
                    "Its models stop working here, and its key is deleted from this computer.",
                    "Remove",
                    Rc::new(move |_, cx| {
                        let id = id.clone();
                        let _ = view.update(cx, |view, cx| view.remove_provider(id, cx));
                    }),
                    window,
                    cx,
                );
            });
        // In a narrow window Remove goes under the rest, not out of sight.
        let row = h_flex()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .items_center()
            .child(states::badge("state", word, tone, cx))
            .child(states::findable(sent_of, sent))
            .child(test)
            .child(remove);
        let row = states::findable(row_of, row);
        if first {
            states::findable(ids::control(PAGE, "providers"), row).into_any_element()
        } else {
            row.into_any_element()
        }
    });
    let format = match provider.format {
        ProviderFormat::Messages => "Messages",
        _ => "Chat completions",
    };
    let models = match provider.models {
        1 => "1 model".to_string(),
        n => format!("{n} models"),
    };
    let refused = inputs
        .models
        .remove_failed
        .as_ref()
        .filter(|(failed, _)| *failed == provider.id)
        .map(|(_, why)| why.clone());
    let description = refused
        .or_else(|| provider.error.clone())
        .unwrap_or_else(|| format!("{format} \u{b7} {models} \u{b7} {}", provider.url));
    SettingItem::new(name.clone(), field)
        .description(SharedString::from(description))
        .keywords([name, "Providers".into(), "API key".into()])
}

fn add(inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let usable = inputs.engine.is_some() && !inputs.offline;
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        Button::new(ids::control(PAGE, "providers.add"))
            .label("Add a provider")
            .small()
            .outline()
            .disabled(!usable)
            .on_click(move |_, window, cx| add_provider::open(view.clone(), window, cx))
    });
    SettingItem::new("Add a provider", field)
        .description("A service that runs models, reached with an API key.")
        .keywords(["Add a provider", "Providers", "API key"])
}

fn keys_note() -> SettingItem {
    SettingItem::render(|_, _, _| {
        states::findable(
            ids::control(PAGE, "providers.keys-note"),
            Alert::info("keys-note", KEYS_NOTE),
        )
        .into_any_element()
    })
    .keywords(["Keys", "API key", "Providers"])
}
