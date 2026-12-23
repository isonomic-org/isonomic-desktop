// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compute's List view: the same facts as the Hardware view, as text. One
//! section for this device with a row per model on it. Not a fallback: it
//! is the view chosen first when motion is reduced.

use ui::component::setting::{SettingField, SettingItem};
use ui::{ParentElement as _, SharedString};

use super::super::data::Loaded;
use super::super::{engine::NEEDS_UPDATE, ids, states};
use super::compute::{memory_words, profile_words, resident_words, NEEDS_COMPUTE, PAGE};
use super::{devices, slug, storage, PageInputs};

fn text(id: SharedString, title: impl Into<SharedString>, said: String) -> SettingItem {
    let title = title.into();
    SettingItem::new(
        title.clone(),
        SettingField::render(move |_, _, _| {
            states::findable(
                id.clone(),
                ui::div().child(SharedString::from(said.clone())),
            )
        }),
    )
    .keywords([title.to_string(), "On this device".into(), "Compute".into()])
}

/// This device as text: what it is, then what is on it.
pub fn on_this_device(inputs: &PageInputs) -> Vec<SettingItem> {
    let row = |name: &str| ids::control(PAGE, &format!("list.{name}"));
    let kind = profile_words(inputs).unwrap_or_else(|| "This device".into());
    let mut rows = vec![
        text(
            row("device"),
            devices::computer_name(),
            format!("{kind} \u{b7} this device"),
        ),
        text(row("memory"), "Memory", memory_words(inputs)),
        text(row("disk"), "Disk", storage::disk_words(inputs)),
        // G10: the fuller hardware profile.
        states::not_available(row("gpu"), "Chip and GPU", NEEDS_UPDATE)
            .keywords(["Chip and GPU", "Compute"]),
        // G10: live samples.
        states::not_available(
            row("meters"),
            "Memory in use, GPU load and speed",
            NEEDS_COMPUTE,
        )
        .keywords(["Memory in use, GPU load and speed", "Compute"]),
    ];
    let models = match (&inputs.engine, &inputs.models.catalogue) {
        (None, _) => Err("Unknown: this needs the engine".to_string()),
        (_, Loaded::Failed(why)) => Err(why.clone()),
        (_, Loaded::Waiting) if inputs.offline => {
            Err("Not known while the engine is not running.".into())
        }
        (_, Loaded::Waiting) => Err("Reading\u{2026}".into()),
        (_, Loaded::Ready(_)) => Ok(inputs.models.installed().unwrap_or_default()),
    };
    match models {
        Err(said) => rows.push(text(row("models"), "Models", said)),
        Ok(models) if models.is_empty() => {
            rows.push(text(row("models"), "Models", "None installed".into()))
        }
        Ok(models) => {
            rows.push(text(
                row("models"),
                "Models",
                match models.len() {
                    1 => "1 model".into(),
                    n => format!("{n} models"),
                },
            ));
            for entry in models {
                rows.push(text(
                    row(&format!("model.{}", slug(&entry.detail.info.id))),
                    entry.detail.info.name.clone(),
                    match entry.detail.info.context_length {
                        Some(tokens) => {
                            format!(
                                "{} \u{b7} {tokens} tokens of context",
                                resident_words(entry)
                            )
                        }
                        None => resident_words(entry),
                    },
                ));
            }
        }
    }
    // G10: which sandboxes run here.
    rows.push(
        states::not_available(row("sandboxes"), "Sandboxes", NEEDS_COMPUTE)
            .keywords(["Sandboxes", "Compute"]),
    );
    rows
}
