// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The open tabs: the strip above the tab on screen, and what is kept of
//! it between runs.
//!
//! The rail lists what can be opened; the strip lists what is open. Home
//! is always the first tab and stays. Each app has one tab for now.
//! Closing an app's tab unloads the app, as the cap on loaded apps does:
//! its work is in the engine and goes on there, and the rail opens it
//! again.
//!
//! What is kept is one [`OpenTabs`] record behind a [`TabStore`]. The
//! shell never says where it is, so the record can move, or there can be
//! one per set of tabs, by handing the shell another store.

use std::sync::Arc;

use isonomic_app::SettingsStore;
use serde_json::{json, Value};
use ui::base::h_flex;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::key_hint::KeyHint;
use ui::component::tab::{Tab as StripTab, TabBar};
use ui::component::{Disableable as _, Icon, Sizable as _, WindowExt as _};
use ui::{
    div, AppContext as _, Context, InteractiveElement as _, IntoElement, Keystroke,
    ParentElement as _, SharedString, Styled as _, TestSupportExt as _, Window,
};

use crate::apps::{Entry, Place, Placeholder};
use crate::{apps::AppHost, Shell, Tab};

/// The open tabs, left to right, without Home: what is kept between runs.
/// A tab is a record of its own, so that more can be kept of it later.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenTabs {
    /// The id of the app each tab is of.
    pub apps: Vec<String>,
}

/// The record's form. A record of another form is left unread.
const VERSION: u64 = 1;

impl OpenTabs {
    pub fn to_value(&self) -> Value {
        let tabs: Vec<Value> = self.apps.iter().map(|app| json!({ "app": app })).collect();
        json!({ "version": VERSION, "tabs": tabs })
    }

    /// The record in `value`; `None` when it isn't one this build reads.
    pub fn from_value(value: &Value) -> Option<Self> {
        if value.get("version")?.as_u64()? != VERSION {
            return None;
        }
        let tabs = value.get("tabs")?.as_array()?;
        let app = |tab: &Value| Some(tab.get("app")?.as_str()?.to_owned());
        Some(Self {
            apps: tabs.iter().filter_map(app).collect(),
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

impl Shell {
    /// Put `entries` on the rail, in order: each app, or its placeholder.
    pub fn mount_lineup(&mut self, entries: Vec<Entry>, host: &AppHost, cx: &mut Context<Self>) {
        for entry in entries {
            match entry {
                Entry::App(app) => self.mount(*app, host.clone(), cx),
                Entry::Soon(place) => self.hold_place(place, cx),
            }
        }
    }

    /// Build the apps in `ids` now, in the background, without opening a
    /// tab: they have work to do whether or not the person looks at them.
    /// Under the cap on loaded apps they are the first to go, and the cap
    /// is next looked at when a tab is opened. An id not on the rail is
    /// passed over.
    pub fn load_at_start(&mut self, ids: &[String], window: &mut Window, cx: &mut Context<Self>) {
        for (index, tab) in self.tabs.iter().enumerate() {
            let Some(app) = tab
                .app
                .as_ref()
                .filter(|_| ids.iter().any(|id| tab.id == id.as_str()))
            else {
                continue;
            };
            app.update(cx, |app, cx| app.load_at_start(window, cx));
            if !self.recent.contains(&index) {
                self.recent.insert(0, index);
            }
        }
    }

    /// Put a placeholder on the rail for an app this build does not have.
    pub fn hold_place(&mut self, place: Place, cx: &mut Context<Self>) {
        self.tabs.push(Tab {
            id: place.id.into(),
            title: place.name.into(),
            icon: place.icon.into(),
            focus: cx.focus_handle(),
            view: cx.new(|_| Placeholder { place }).into(),
            app: None,
        });
        cx.notify();
    }

    /// Bring back the tabs `store` has, and keep them there from now on.
    /// Called once the rail is filled: a tab of an app that is not on it
    /// is dropped. Home stays on screen, and an app is built only when its
    /// tab is chosen.
    pub fn keep_tabs_in(&mut self, store: Arc<dyn TabStore>, cx: &mut Context<Self>) {
        for app in store.load().unwrap_or_default().apps {
            let found = self.tabs.iter().position(|tab| tab.id == app.as_str());
            if let Some(index) = found.filter(|index| !self.open.contains(index)) {
                self.open.push(index);
            }
        }
        self.tab_store = Some(store);
        cx.notify();
    }

    /// The ids of the open tabs, left to right.
    pub fn open_tabs(&self) -> Vec<&str> {
        self.open
            .iter()
            .map(|&index| self.tabs[index].id.as_ref())
            .collect()
    }

    /// Note that the tab at `index` is open: on the strip, after the
    /// others, unless it is there already.
    pub(crate) fn note_open(&mut self, index: usize) {
        if !self.open.contains(&index) {
            self.open.push(index);
            self.save_tabs();
        }
    }

    fn save_tabs(&self) {
        let Some(store) = &self.tab_store else {
            return;
        };
        // The Preview and Data tabs show what they were handed in this run.
        let kept = |id: &str| ![crate::preview::PREVIEW_TAB, crate::data::DATA_TAB].contains(&id);
        store.save(&OpenTabs {
            apps: self
                .open_tabs()
                .into_iter()
                .skip(1)
                .filter(|id| kept(id))
                .map(str::to_owned)
                .collect(),
        });
    }

    /// Close the tab with `id`. An app is unloaded, and the rail opens it
    /// again. When the tab was on screen, the one that takes its place on
    /// the strip is shown, or the last. `false` for Home, which stays, and
    /// for a tab that is not open.
    pub fn close_tab(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let at = self.open.iter().position(|&i| self.tabs[i].id == id);
        let Some(at) = at.filter(|&at| at > 0) else {
            return false;
        };
        let index = self.open.remove(at);
        self.save_tabs();
        // Before the next tab is shown: an app on its way out must not
        // count towards the cap on loaded apps, or another would go too.
        self.recent.retain(|&i| i != index);
        if let Some(app) = &self.tabs[index].app {
            app.update(cx, |app, cx| app.close(cx));
        }
        if index == self.selected {
            let next = self.open[at.min(self.open.len() - 1)];
            // Settings, where it is on show, stays there.
            self.bring(next, window, cx);
            // The closed tab's own focus went with it.
            if !self.settings.shown {
                self.tabs[next].focus.focus(window, cx);
            }
        }
        cx.notify();
        true
    }

    /// Close the tab on screen; Home and Settings stay.
    pub fn close_shown_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs_on_show(window, cx) && !self.settings.shown {
            let id = self.tabs[self.selected].id.clone();
            self.close_tab(&id, window, cx);
        }
    }

    /// Show the tab after the one on screen, or before it with `back`,
    /// going round at the ends.
    pub fn step_tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.open.iter().position(|&i| i == self.selected);
        let Some(at) = at.filter(|_| self.tabs_on_show(window, cx)) else {
            return;
        };
        let count = self.open.len();
        let next = if back { at + count - 1 } else { at + 1 } % count;
        self.select(self.open[next], window, cx);
    }

    /// Whether the keys reach the tabs: first run and a model install stand
    /// in for them, and a dialog or a drawer is answered first.
    fn tabs_on_show(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.first_run.is_none()
            && self.install.is_none()
            && !window.has_active_dialog(cx)
            && !window.has_active_drawer(cx)
    }

    /// Bring the tab at `index` into view on a strip too long for the window.
    pub(crate) fn reveal(&self, index: usize) {
        if let Some(at) = self.open.iter().position(|&i| i == index) {
            self.strip_scroll.scroll_to_item(at);
        }
    }

    /// The strip of open tabs.
    pub(crate) fn strip(&self, cx: &Context<Self>) -> impl IntoElement {
        let tabs = self.open.iter().enumerate().map(|(at, &index)| {
            let tab = &self.tabs[index];
            let icon = div()
                .id(SharedString::from(format!("tab-{}", tab.id)))
                .test_support();
            let icon = match crate::view::catalog_icon(&tab.icon) {
                Some(name) => icon.child(Icon::from(name).small()),
                // As on the rail: the app's initial stands in.
                None => icon.child(tab.title.chars().take(1).collect::<String>()),
            };
            let shown = StripTab::new().aria_label(tab.title.clone()).child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(icon)
                    .child(tab.title.clone()),
            );
            if at == 0 {
                return shown;
            }
            let id = tab.id.clone();
            let close = Button::new(SharedString::from(format!("tab-close-button-{}", tab.id)))
                .ghost()
                .xsmall()
                .icon(Icon::from(ui::assets::IconName::Close))
                .tooltip("Close tab")
                .accessibility_label(format!("Close {}", tab.title))
                .on_click(cx.listener(move |shell, _, window, cx| {
                    // Or the tab under the button would be chosen.
                    cx.stop_propagation();
                    shell.close_tab(&id, window, cx);
                }));
            shown.pr_1().suffix(
                div()
                    .id(SharedString::from(format!("tab-close-{}", tab.id)))
                    .test_support()
                    .child(close),
            )
        });
        let mut bar = TabBar::new("tab-strip-bar")
            .track_scroll(&self.strip_scroll)
            .children(tabs)
            .on_click(cx.listener(|shell, at: &usize, window, cx| {
                if let Some(&index) = shell.open.get(*at) {
                    shell.select(index, window, cx);
                }
            }));
        let key = Keystroke::parse(crate::finder::KEY).map(|key| KeyHint::format(&key));
        let search = Button::new("strip-search-button")
            .ghost()
            .small()
            .icon(Icon::from(ui::assets::IconName::Search))
            .tooltip(format!("Search ({})", key.unwrap_or_default()))
            .accessibility_label("Search")
            .disabled(!self.can_search())
            .on_click(cx.listener(|shell, _, window, cx| shell.open_finder(window, cx)));
        let search = h_flex()
            .h_full()
            .px_2()
            .items_center()
            .child(div().id("strip-search").test_support().child(search));
        // Settings stands in for every tab.
        let at = self.open.iter().position(|&i| i == self.selected);
        if let Some(at) = at.filter(|_| !self.settings.shown) {
            bar = bar.selected_index(at);
        }
        div()
            .id("tab-strip")
            .test_support()
            .w_full()
            .flex_shrink_0()
            .child(bar.suffix(search))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_reads_back_as_it_was_kept() {
        let open = OpenTabs {
            apps: vec!["com.isonomic.docs".into(), "com.isonomic.chat".into()],
        };
        assert_eq!(OpenTabs::from_value(&open.to_value()), Some(open));
    }

    #[test]
    fn what_a_tab_gains_later_is_passed_over_and_another_form_is_left() {
        let later = json!({
            "version": 1,
            "tabs": [{ "app": "a", "place": "isonomic://a/1" }, { "app": 7 }, "b"],
        });
        let read = OpenTabs::from_value(&later).unwrap();
        assert_eq!(read.apps, ["a"]);
        assert_eq!(
            OpenTabs::from_value(&json!({ "version": 2, "tabs": [] })),
            None
        );
        assert_eq!(OpenTabs::from_value(&json!("tabs")), None);
    }
}
