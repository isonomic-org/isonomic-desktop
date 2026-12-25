// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Backups: snapshots of the Capsule to a folder, on a schedule, and
//! restoring them. Nothing in the engine makes or restores backups yet
//! (G3), so the page is drawn whole with every control waiting. What is
//! fixed in this version (how many are kept) is said now.

use ui::component::setting::{SettingField, SettingItem};

use super::super::{engine::NEEDS_UPDATE, ids, states};
use super::PageInputs;

pub const PAGE: &str = "backups";

/// Said before anything is set up. Nothing below can be set yet, so it
/// does not ask for a folder.
pub const NONE_YET: &str =
    "No backups yet. Backing up needs an engine update; nothing below can be set until then.";

/// How many are kept, fixed in this version.
pub const KEEP: &str = "7 daily, 4 weekly, 12 monthly";

/// Said under Keep, since nothing is backed up yet.
pub const KEEP_WHEN: &str = "How many will be kept once backups start.";

/// The control first on the page, for tests.
pub const FIRST: &str = "none-yet";

fn tag(item: SettingItem, title: &str) -> SettingItem {
    item.keywords([title, "Backups"])
}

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

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, _: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Automatic backups" => vec![
            tag(
                SettingItem::render(|_, _, _| {
                    states::empty(ids::control(PAGE, FIRST), "No backups", NONE_YET, None)
                }),
                "Automatic backups",
            ),
            waits("automatic", "Back up automatically"),
            waits("how-often", "How often"),
            waits("destination", "Destination folder")
                .description("Models are not backed up. They can be downloaded again."),
            tag(
                SettingItem::new(
                    "Keep",
                    SettingField::render(|_, _, _| {
                        states::findable(ids::control(PAGE, "keep"), KEEP)
                    }),
                )
                .description(KEEP_WHEN),
                "Keep",
            ),
        ],
        "Status" => vec![
            waits("status", "Last good backup"),
            waits("now", "Back up now"),
        ],
        "Snapshots" => vec![waits("snapshots", "Recent snapshots")],
        "Restore" => vec![
            waits("restore", "Restore from a backup"),
            later("move-to-another-computer", "Move to another computer"),
        ],
        "Cloud copy" => vec![later("vault", "Isonomic Vault")],
        _ => return None,
    };
    Some(items)
}
