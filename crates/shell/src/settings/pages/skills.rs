// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Skills: saved ways of doing a task that apps can use. The engine has
//! no skills call yet (G16), so the page is drawn whole and says "Not
//! available yet"; Add and Import wait too. The window keeps no skills
//! list of its own, since no app would read it.

use ui::component::alert::Alert;
use ui::component::setting::SettingItem;

use super::super::{engine::NEEDS_UPDATE, ids, states};
use super::PageInputs;

pub const PAGE: &str = "skills";

/// Said under the list.
pub const CHAT_SAVES_NONE: &str = "Isonomic Chat does not save skills on its own.";

/// The control first on the page, for tests.
pub const FIRST: &str = "list";

fn tag(item: SettingItem, title: &str) -> SettingItem {
    item.keywords([title, "Skills"])
}

fn waits(name: &str, title: &'static str) -> SettingItem {
    tag(
        states::not_available(ids::control(PAGE, name), title, NEEDS_UPDATE),
        title,
    )
}

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, _inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Saved skills" => vec![
            waits(FIRST, "Saved skills, with search"),
            tag(
                SettingItem::render(|_, _, _| {
                    states::findable(
                        ids::control(PAGE, "chat-saves-none"),
                        Alert::info("note", CHAT_SAVES_NONE),
                    )
                }),
                "Saved skills",
            ),
        ],
        "Add a skill" => vec![
            waits("add", "Add a skill"),
            waits("import", "Import a skill from a file"),
        ],
        _ => return None,
    };
    Some(items)
}
