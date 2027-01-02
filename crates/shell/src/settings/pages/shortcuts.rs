// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Keyboard shortcuts: the keys the window handles, read only, as the
//! window bound them. Only keys the window really handles are listed; apps
//! list theirs once they can report them (G12). A key that opens Isonomic
//! from anywhere needs a system-wide key the window cannot register yet.

use ui::assets::IconName;
use ui::component::setting::{SettingField, SettingItem};
use ui::extra::shortcut_keys::ShortcutKeys;
use ui::{IntoElement as _, SharedString};

use super::super::data_privacy::Shortcut;
use super::super::{ids, states};
use super::{slug, PageInputs};

pub const PAGE: &str = "keyboard-shortcuts";

/// Kept for the day the window registers a system-wide key.
pub const OPEN_ANYWHERE: &str = "shortcuts.open_anywhere";

/// The control first on the page, for tests.
pub const FIRST: &str = "search";

/// The rows of the section `title`, or `None` when it is not this page's.
/// `searched` is false for the copies of a section on later tabs.
pub fn items(title: &str, searched: bool, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Shortcuts" => shortcuts(searched, inputs),
        "Global keys" => vec![
            states::not_available(
                ids::control(PAGE, "open-anywhere"),
                "Open Isonomic from anywhere",
                "A key that works in every app needs an update to Isonomic.",
            ),
            states::later(
                ids::control(PAGE, "hold-to-talk"),
                "Hold-to-talk key",
                "Comes in a later version.",
            ),
        ],
        "Reset" => vec![
            states::later(
                ids::control(PAGE, "change-keys"),
                "Change keys",
                "Comes in a later version.",
            ),
            states::later(
                ids::control(PAGE, "restore-defaults"),
                "Restore defaults",
                "Comes in a later version.",
            ),
        ],
        _ => return None,
    };
    Some(items)
}

/// The shortcuts whose name or keys hold what is sought.
pub fn matching<'a>(shortcuts: &'a [Shortcut], sought: &str) -> Vec<&'a Shortcut> {
    let sought = sought.trim().to_lowercase();
    shortcuts
        .iter()
        .filter(|s| {
            sought.is_empty()
                || s.name.to_lowercase().contains(&sought)
                || s.keys.to_lowercase().contains(&sought)
        })
        .collect()
}

fn shortcuts(searched: bool, inputs: &PageInputs) -> Vec<SettingItem> {
    let (now, view) = (inputs.shortcut_search.clone(), inputs.view.clone());
    let search = SettingItem::new(
        "Search shortcuts",
        SettingField::input(
            move |_| SharedString::from(now.clone()),
            move |typed: SharedString, cx| {
                let _ = view.update(cx, |view, cx| view.search_shortcuts(typed.to_string(), cx));
            },
        ),
    );
    let mut items = vec![if searched {
        search.keywords(["Search shortcuts", "Keyboard shortcuts"])
    } else {
        search
    }];
    let shown = matching(&inputs.shortcuts, &inputs.shortcut_search);
    if shown.is_empty() {
        let id = ids::section(PAGE, "Shortcuts");
        let none = if inputs.shortcuts.is_empty() {
            ("No shortcuts", "This window has no keys of its own.")
        } else {
            ("No match", "Try other words.")
        };
        let empty = SettingItem::render(move |_, _, _| {
            states::empty(id.clone(), IconName::Keyboard, none.0, none.1, None)
        });
        items.push(if searched {
            empty.keywords(["Shortcuts", "Keyboard shortcuts"])
        } else {
            empty
        });
        return items;
    }
    for (ix, shortcut) in shown.into_iter().enumerate() {
        let keys = shortcut.keys.clone();
        let id = ids::control(PAGE, &slug(&shortcut.name));
        let first = ix == 0;
        let field = SettingField::render(move |_, _, _| {
            let shown = states::findable(id.clone(), ShortcutKeys::new("keys", keys.clone()));
            if first {
                states::findable(ids::section(PAGE, "Shortcuts"), shown).into_any_element()
            } else {
                shown.into_any_element()
            }
        });
        let item = SettingItem::new(SharedString::from(shortcut.name.clone()), field);
        items.push(if searched {
            item.keywords([shortcut.name.as_str(), "Keyboard shortcuts"])
        } else {
            item
        });
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_by_name_or_keys() {
        let list = vec![
            Shortcut {
                name: "Quit Isonomic".into(),
                keys: "cmd-q".into(),
            },
            Shortcut {
                name: "Open Settings".into(),
                keys: "cmd-,".into(),
            },
        ];
        assert_eq!(matching(&list, "").len(), 2);
        assert_eq!(matching(&list, " settings ")[0].name, "Open Settings");
        assert_eq!(matching(&list, "cmd-q")[0].name, "Quit Isonomic");
        assert!(matching(&list, "zzz").is_empty());
    }
}
