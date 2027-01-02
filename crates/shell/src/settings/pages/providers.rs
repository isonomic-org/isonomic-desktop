// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Models, Providers: the model providers connected, each with its state,
//! what was sent to it, Test connection and Remove; adding one ("Test and
//! add": the engine checks the key first); and where keys are kept.
//! Through `models.providers`, `provider_add`, `provider_remove`,
//! `provider_test` and `usage`. The engine sends no event when providers
//! change, so the list is read again after each action.

use std::rc::Rc;
use ui::assets::IconName;

use isonomic_proto::providers::{ModelProvider, ProviderFormat, ProviderState};
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::setting::{SettingField, SettingItem};
use ui::component::spinner::Spinner;
use ui::component::{Disableable as _, Sizable as _};
use ui::extra::common::Tone;
use ui::{IntoElement, SharedString};

use super::super::data::{Loaded, Tested};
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
                            IconName::Cloud,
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
    let testing = inputs.models.testing.contains(&id);
    let tested = inputs.models.tested.get(&id).cloned();
    let sent = inputs.models.sent(&id);
    let usable = !inputs.offline;
    let view = inputs.view.clone();
    let shown = name.clone();
    let field = SettingField::render(move |_, window, cx| {
        let (view, id, shown) = (view.clone(), id.clone(), shown.clone());
        let test = Button::new(row_id(&id, "test"))
            .label("Test connection")
            .small()
            .ghost()
            .disabled(testing || !usable)
            .on_click({
                let (view, id) = (view.clone(), id.clone());
                move |_, _, cx| {
                    let id = id.clone();
                    let _ = view.update(cx, |view, cx| view.test_provider(id, cx));
                }
            });
        // While a test runs, the library's spinner says so; then how it went.
        let running = testing.then(|| {
            let running = row_id(&id, "test-running");
            states::findable(
                running.clone(),
                Spinner::new()
                    .small()
                    .loading_label(running, format!("Testing {shown}")),
            )
            .into_any_element()
        });
        let outcome = tested.as_ref().filter(|_| !testing).map(|tested| {
            let (word, tone) = match tested {
                Tested::Passed => (PASSED, Tone::Success),
                Tested::Failed(_) => (FAILED, Tone::Danger),
            };
            states::findable(
                row_id(&id, "tested"),
                states::badge("tested", word, tone, cx),
            )
            .into_any_element()
        });
        let sent = sent_badge(&id, &sent, window, cx);
        let row_of = row_id(&id, "");
        let remove = Button::new(row_id(&id, "remove"))
            .label("Remove")
            .small()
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
        states::row_end(
            Some(row_of),
            first.then(|| ids::control(PAGE, "providers")),
            [
                states::badge("state", word, tone, cx).into_any_element(),
                sent,
            ]
            .into_iter()
            .chain(running)
            .chain(outcome)
            .chain([test.into_any_element(), remove.into_any_element()]),
        )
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
    let test_failed = match inputs.models.tested.get(&provider.id) {
        Some(Tested::Failed(why)) if !testing => Some(why.clone()),
        _ => None,
    };
    let description = refused
        .or(test_failed)
        .or_else(|| provider.error.clone())
        .unwrap_or_else(|| format!("{format} \u{b7} {models} \u{b7} {}", provider.url));
    SettingItem::new(name.clone(), field)
        .description(SharedString::from(description))
        .keywords([name, "Providers".into(), "API key".into()])
}

/// What a passed and a failed Test connection say on the row.
pub const PASSED: &str = "Connection works";
pub const FAILED: &str = "Connection failed";

/// What was sent to a provider's models: the count once read, a quiet
/// word while it is read, and the engine's words on hover when it failed.
fn sent_badge(
    id: &str,
    sent: &Loaded<u64>,
    window: &mut ui::Window,
    cx: &mut ui::App,
) -> ui::AnyElement {
    let sent_of = row_id(id, "sent");
    let words = match sent {
        Loaded::Ready(tokens) => sent_words(*tokens),
        Loaded::Waiting => "Sent: reading\u{2026}".to_string(),
        Loaded::Failed(_) => "Sent: unknown".to_string(),
    };
    let badge = states::badge("sent", words, Tone::Neutral, cx);
    match sent {
        Loaded::Failed(why) => {
            let why = states::why(
                row_id(id, "sent-why"),
                badge,
                "Sent",
                why.clone(),
                window,
                cx,
            );
            states::findable(sent_of, why).into_any_element()
        }
        _ => states::findable(sent_of, badge).into_any_element(),
    }
}

/// The input tokens sent, in words, with its thousands grouped.
pub fn sent_words(tokens: u64) -> String {
    let digits = tokens.to_string();
    let mut grouped = String::new();
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let unit = if tokens == 1 { "token" } else { "tokens" };
    format!("Sent: {grouped} {unit}")
}

fn add(inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let usable = inputs.engine.is_some() && !inputs.offline;
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        Button::new(ids::control(PAGE, "providers.add"))
            .label("Add a provider")
            .small()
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
            states::note("keys-note", KEYS_NOTE),
        )
        .into_any_element()
    })
    .keywords(["Keys", "API key", "Providers"])
}
