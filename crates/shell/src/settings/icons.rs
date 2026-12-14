// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Icons for Settings: the library's own set, named as its files are.

use std::collections::HashMap;
use std::sync::OnceLock;

use ui::assets::IconName;
use ui::component::Icon;

/// The library's icon called `name`, when its set has one.
pub fn named(name: &str) -> Option<IconName> {
    static BY_NAME: OnceLock<HashMap<String, IconName>> = OnceLock::new();
    let all = BY_NAME.get_or_init(|| {
        IconName::ALL
            .iter()
            .map(|icon| {
                let path = icon.path().to_string();
                let name = path.trim_start_matches("icons/").trim_end_matches(".svg");
                (name.to_string(), *icon)
            })
            .collect()
    });
    all.get(name).copied()
}

/// The icon called `name`, or none drawn when the set has no such icon.
pub fn icon(name: &str) -> Icon {
    named(name).map_or_else(Icon::empty, Icon::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_s_icon_is_in_the_library() {
        assert!(named("settings").is_some());
        for page in super::super::nav::pages() {
            assert!(named(page.icon).is_some(), "{}: {}", page.key, page.icon);
        }
    }
}
