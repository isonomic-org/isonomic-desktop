// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Memory: what Isonomic remembers, by kind and by app. The engine has no
//! memory interface yet (G2, isonomic-sdk#13), so the page is drawn whole
//! and every row that would read or change memory says "Not available
//! yet". The window keeps no memory of its own.

use ui::assets::IconName;
use ui::component::setting::SettingItem;

use super::super::{engine::NEEDS_UPDATE, ids, states};
use super::{slug, PageInputs};

pub const PAGE: &str = "memory";

/// Said under the page.
pub const NOTE: &str =
    "Memory never leaves this device. With an outside model, memory is not used.";

/// Said under the list.
pub const NEVER_STORED: &str = "Isonomic never stores passwords, card numbers or recovery words.";

/// The control first on the page, for tests.
pub const FIRST: &str = "use-memory";

fn tag(item: SettingItem, title: &str) -> SettingItem {
    item.keywords([title, "Memory"])
}

/// A row that waits on the engine's memory interface.
fn waits(name: &str, title: &'static str) -> SettingItem {
    tag(
        states::not_available(ids::control(PAGE, name), title, NEEDS_UPDATE),
        title,
    )
}

fn later(name: &str, title: &'static str) -> SettingItem {
    tag(
        states::later(ids::control(PAGE, name), title, "Comes in a later version."),
        title,
    )
}

/// A line of words under the id `name`.
fn words(name: &str, title: &'static str, said: &'static str) -> SettingItem {
    let id = ids::control(PAGE, name);
    tag(
        SettingItem::render(move |_, _, _| {
            states::findable(id.clone(), states::note("note", said))
        }),
        title,
    )
}

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Switches" => vec![
            waits(FIRST, "Use memory"),
            later("suggest", "Suggest things to remember"),
        ],
        "What Isonomic knows" => vec![
            waits("list", "Memories, by kind, with search"),
            waits("add", "Add a memory"),
            words("never-stored", "What is never stored", NEVER_STORED),
            later("behaviour", "How Isonomic should behave"),
            later("other-people", "About other people"),
            later("history", "History of a memory"),
            later("unused", "Not used in 6 months"),
            later("per-project", "Per-project memory"),
        ],
        "Per app" => per_app(inputs),
        "Data" => vec![
            waits("figures", "Memory on this computer"),
            later("export", "Export memory"),
            later("import", "Import memory"),
            waits("reset", "Reset memory"),
        ],
        "Notes" => vec![words("note", "Notes", NOTE)],
        _ => return None,
    };
    Some(items)
}

/// Which apps may read and write shared memory: one row per app on the
/// window, waiting on memory grants in the engine.
fn per_app(inputs: &PageInputs) -> Vec<SettingItem> {
    if inputs.apps.is_empty() {
        let id = ids::section(PAGE, "Per app");
        return vec![tag(
            SettingItem::render(move |_, _, _| {
                states::empty(
                    id.clone(),
                    IconName::Apps,
                    "No apps",
                    "No app is installed.",
                    None,
                )
            }),
            "Per app",
        )];
    }
    inputs
        .apps
        .iter()
        .map(|app| {
            let id = ids::control(PAGE, &format!("app.{}", slug(&app.id)));
            states::not_available(id, app.name.clone(), NEEDS_UPDATE)
                .description("May read and write shared memory.")
                .keywords([app.name.as_str(), "Per app", "Memory"])
        })
        .collect()
}
