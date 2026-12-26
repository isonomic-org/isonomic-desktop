// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The stable ids of Settings, by one rule: `<area>.<screen>.<control>`.
//! The area is `settings`, the screen a page's key (`models`), and the
//! control a section's name in words and dashes (`privacy-performance`) or
//! a control's own name (`offline.open-engine`). Tests and checks find a
//! control by its id, so an id changes only with the control.
//!
//! Every id here is listed in `qa/inventory/settings*.yaml`.

use ui::SharedString;

use super::pages::slug;

/// The area: the element that holds the whole of Settings.
pub const AREA: &str = "settings";

/// The library's settings window inside it.
pub const WINDOW: &str = "settings.window";

/// The banner over every page that says a change could not be saved.
pub const SAVE_FAILED: &str = "settings.save-failed";

/// The page `key` while it is on show: `settings.general`.
pub fn page(key: &str) -> SharedString {
    format!("{AREA}.{key}").into()
}

/// The section `title` of the page `key`: `settings.general.language-region`.
pub fn section(key: &str, title: &str) -> SharedString {
    control(key, &slug(title))
}

/// The control `name` on the page `key`: `settings.account.recovery-kit`.
pub fn control(key: &str, name: &str) -> SharedString {
    format!("{AREA}.{key}.{name}").into()
}

/// A part of the control `id`: `settings.engine.offline.open-engine`.
pub fn part(id: &str, name: &str) -> SharedString {
    format!("{id}.{name}").into()
}

/// The id of every row that can't be used yet, which the window leaves
/// out.
pub const PLACEHOLDER: &str = "settings.placeholder";

/// The banner on the page `key` that says the engine is not running.
pub fn offline(key: &str) -> SharedString {
    control(key, "offline")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_follow_area_screen_control() {
        assert_eq!(page("general"), "settings.general");
        assert_eq!(
            section("models", "Privacy & performance"),
            "settings.models.privacy-performance"
        );
        assert_eq!(
            part(&offline("devices"), "open-engine"),
            "settings.devices.offline.open-engine"
        );
    }
}
