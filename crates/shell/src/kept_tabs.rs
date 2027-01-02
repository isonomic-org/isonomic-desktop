// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What is kept of the open tabs between runs: one [`OpenTabs`] record
//! behind a [`TabStore`]. The shell never says where it is, so the record
//! can move, or there can be one per set of tabs, by handing the shell
//! another store.

use std::sync::Arc;

use isonomic_app::SettingsStore;
use serde_json::{json, Value};

/// The open tabs, left to right, and which was on screen: what is kept
/// between runs. A tab is a record of its own, so that more can be kept of
/// it later.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenTabs {
    /// The id of the app each tab is of. An app with several is there
    /// several times.
    pub apps: Vec<String>,
    /// Which of them was on screen, by its place in `apps`.
    pub shown: Option<usize>,
}

/// The record's form. The form before it, which kept no tab on screen, is
/// still read; a record of any other form is left unread.
const VERSION: u64 = 2;

impl OpenTabs {
    pub fn to_value(&self) -> Value {
        let tabs: Vec<Value> = self.apps.iter().map(|app| json!({ "app": app })).collect();
        json!({ "version": VERSION, "tabs": tabs, "shown": self.shown })
    }

    /// The record in `value`; `None` when it isn't one this build reads.
    /// A tab that can't be read is passed over, and the one on screen is
    /// counted among those read.
    pub fn from_value(value: &Value) -> Option<Self> {
        let version = value.get("version")?.as_u64()?;
        if version != 1 && version != VERSION {
            return None;
        }
        let tabs = value.get("tabs")?.as_array()?;
        let app = |tab: &Value| Some(tab.get("app")?.as_str()?.to_owned());
        let shown = value.get("shown").and_then(Value::as_u64);
        let shown = shown.and_then(|at| usize::try_from(at).ok());
        let read: Vec<(usize, String)> = tabs
            .iter()
            .enumerate()
            .filter_map(|(at, tab)| Some((at, app(tab)?)))
            .collect();
        Some(Self {
            shown: shown.and_then(|shown| read.iter().position(|(at, _)| *at == shown)),
            apps: read.into_iter().map(|(_, app)| app).collect(),
        })
    }
}

/// Keeps one window's open tabs between runs.
pub trait TabStore: 'static {
    fn load(&self) -> Option<OpenTabs>;
    fn save(&self, open: &OpenTabs);
}

/// The open tabs in the window's own settings, under a key of their own.
pub struct SettingsTabs(pub Arc<dyn SettingsStore>);

/// The key the open tabs are kept under.
pub const TABS_KEY: &str = "tabs";

impl TabStore for SettingsTabs {
    fn load(&self) -> Option<OpenTabs> {
        OpenTabs::from_value(&self.0.get(crate::settings::APP, TABS_KEY)?)
    }

    fn save(&self, open: &OpenTabs) {
        self.0.set(crate::settings::APP, TABS_KEY, open.to_value());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_reads_back_as_it_was_kept() {
        let open = OpenTabs {
            apps: vec!["com.isonomic.docs".into(), "com.isonomic.chat".into()],
            shown: Some(1),
        };
        assert_eq!(OpenTabs::from_value(&open.to_value()), Some(open));
    }

    #[test]
    fn what_a_tab_gains_later_is_passed_over_and_another_form_is_left() {
        let later = json!({
            "version": 2,
            "tabs": [{ "app": 7 }, { "app": "a", "place": "isonomic://a/1" }, "b"],
            "shown": 1,
        });
        let read = OpenTabs::from_value(&later).unwrap();
        assert_eq!(read.apps, ["a"]);
        assert_eq!(read.shown, Some(0), "the one on screen, among those read");
        assert_eq!(
            OpenTabs::from_value(&json!({ "version": 3, "tabs": [] })),
            None
        );
        assert_eq!(OpenTabs::from_value(&json!("tabs")), None);
    }

    #[test]
    fn a_record_of_the_form_before_is_read_with_no_tab_on_screen() {
        let before = json!({ "version": 1, "tabs": [{ "app": "a" }, { "app": "b" }] });
        let read = OpenTabs::from_value(&before).unwrap();
        assert_eq!(read.apps, ["a", "b"]);
        assert_eq!(read.shown, None);
    }

    #[test]
    fn a_tab_on_screen_that_was_not_read_is_none() {
        let gone = json!({ "version": 2, "tabs": [{ "app": "a" }, "b"], "shown": 1 });
        assert_eq!(OpenTabs::from_value(&gone).unwrap().shown, None);
    }
}
