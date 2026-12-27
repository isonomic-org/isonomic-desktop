// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The open tabs: the strip above the tab on screen, and what is kept of
//! it between runs.
//!
//! The lineup holds what can be opened; the strip lists what is open. With
//! no tab open the window says so ([`NO_TABS`]), and the plus still opens
//! apps; that is not a tab, so it is never listed, closed, stepped to or
//! kept. An app can have any number of tabs,
//! and each is built on its own, so what is done in one does not show in
//! another. A link or a search goes to the tab of an app shown last; the
//! plus after the tabs always opens a new one. Closing a tab unloads its
//! view of the app, as the cap on loaded apps does: its work is in the
//! engine and goes on there.
//!
//! What is kept is one [`OpenTabs`] record behind a [`TabStore`]. The
//! shell never says where it is, so the record can move, or there can be
//! one per set of tabs, by handing the shell another store.

use std::sync::Arc;

use isonomic_app::{Attention, SettingsStore};
use serde_json::{json, Value};
use ui::base::h_flex;
use ui::component::badge::Badge;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::menu::{DropdownMenu as _, PopupMenuItem};
use ui::component::tab::{Tab as StripTab, TabBar};
use ui::component::{Icon, Sizable as _, WindowExt as _};
use ui::{
    div, AnyElement, AnyView, AppContext as _, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, Styled as _, TestSupportExt as _, Window,
};

use crate::apps::{AppHost, AppTab, Entry, Place, Placeholder};
use crate::{Listed, Shell};

/// An open tab.
pub(crate) struct OpenTab {
    /// Names the tab while it is open: the app's id for the app's first
    /// tab, then the id with the lowest number that is free (`…chat-2`).
    pub(crate) id: SharedString,
    /// What it is a tab of, by its place in the lineup.
    pub(crate) of: usize,
    pub(crate) view: AnyView,
    /// Set for an app's tab: this tab's own view of the app.
    pub(crate) app: Option<Entity<AppTab>>,
}

/// The open tabs, left to right: what is kept between runs.
/// A tab is a record of its own, so that more can be kept of it later.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenTabs {
    /// The id of the app each tab is of. An app with several is there
    /// several times.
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

/// What the window shows while no tab is open, as tab ids name it. It is
/// first in the lineup.
pub const NO_TABS: &str = "no-tabs";

/// Whether the lineup's entry at `of` is something a tab shows: every
/// entry but the first, which is "No tabs open" in their place.
pub(crate) fn names_a_tab(of: usize) -> bool {
    of != 0
}

/// Where `listed`'s first entry, "No tabs open", stands in for the tabs.
pub(crate) fn no_tab(listed: &[Listed]) -> OpenTab {
    OpenTab {
        id: NO_TABS.into(),
        of: 0,
        view: listed[0].view.clone(),
        app: None,
    }
}

impl Shell {
    /// Whether `open[at]` is a tab, not "No tabs open" in their place.
    pub(crate) fn is_tab(&self, at: usize) -> bool {
        names_a_tab(self.open[at].of)
    }

    /// Whether a tab is on screen, or behind Settings.
    pub(crate) fn tab_open(&self) -> bool {
        self.is_tab(self.selected)
    }

    /// Where in the lineup what can be opened as `id` is.
    pub(crate) fn openable(&self, id: &str) -> Option<usize> {
        let of = self.listed.iter().position(|entry| entry.id == id)?;
        names_a_tab(of).then_some(of)
    }

    /// Put `entries` in the lineup, in order: each app, or its placeholder.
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
    /// is next looked at when a tab is opened. An id not in the lineup is
    /// passed over.
    pub fn load_at_start(&mut self, ids: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let named = |entry: &&Listed| ids.iter().any(|id| entry.id == id.as_str());
        for entry in self.listed.iter().filter(named) {
            if let Some(app) = &entry.app {
                app.update(cx, |app, cx| app.load_at_start(window, cx));
            }
        }
    }

    /// Put a placeholder in the lineup for an app this build does not have.
    pub fn hold_place(&mut self, place: Place, cx: &mut Context<Self>) {
        self.listed.push(Listed {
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
    /// Called once the lineup is filled: a tab of an app that is not in it
    /// is dropped. The first is shown, and the app of each other is built
    /// only when its tab is chosen.
    pub fn keep_tabs_in(
        &mut self,
        store: Arc<dyn TabStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for app in store.load().unwrap_or_default().apps {
            let found = self.listed.iter().position(|e| e.id == app.as_str());
            let Some(of) = found else {
                continue;
            };
            if self.listed[of].app.is_some() || self.last_shown(of).is_none() {
                self.add_tab(of, cx);
            }
        }
        self.tab_store = Some(store);
        if let Some(first) = (0..self.open.len()).find(|&at| self.is_tab(at)) {
            self.bring(first, window, cx);
        }
        cx.notify();
    }

    /// The ids of the open tabs, left to right.
    pub fn open_tabs(&self) -> Vec<&str> {
        self.tabs().map(|(_, tab)| tab.id.as_ref()).collect()
    }

    /// The open tabs, left to right, each with where it is in `open`.
    pub(crate) fn tabs(&self) -> impl Iterator<Item = (usize, &OpenTab)> {
        let open = self.open.iter().enumerate();
        open.filter(|(_, tab)| names_a_tab(tab.of))
    }

    /// The open tab of what the lineup holds at `of` that was shown last;
    /// of tabs not shown since the start, the rightmost.
    pub(crate) fn last_shown(&self, of: usize) -> Option<usize> {
        let tabs = self.open.iter().enumerate().filter(|(_, tab)| tab.of == of);
        let when = |tab: &OpenTab| self.recent.iter().position(|id| *id == tab.id);
        tabs.max_by_key(|(at, tab)| (*at == self.selected, when(tab)))
            .map(|(at, _)| at)
    }

    /// The tab to go to for what the lineup holds at `of`: the one shown
    /// last, or a new one when none is open.
    pub(crate) fn tab_of(&mut self, of: usize, cx: &mut Context<Self>) -> usize {
        match self.last_shown(of) {
            Some(at) => at,
            None => {
                let at = self.add_tab(of, cx);
                self.save_tabs();
                at
            }
        }
    }

    /// Open a new tab of the app with `id` after the others and show it,
    /// whether or not the app has one. What can only be once, such as a
    /// placeholder, is shown. `false` if the lineup has nothing of that name.
    pub fn new_tab(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(of) = self.openable(id) else {
            return false;
        };
        // A placeholder is there once.
        let at = if self.listed[of].app.is_some() {
            let at = self.add_tab(of, cx);
            self.save_tabs();
            at
        } else {
            self.tab_of(of, cx)
        };
        self.select(at, window, cx);
        true
    }

    /// Add a tab at the end. The first of an app shows the view the lineup
    /// holds, which may be built already; each other has a view of its own.
    /// "No tabs open" stays until the tab is shown ([`Shell::bring`]).
    fn add_tab(&mut self, of: usize, cx: &mut Context<Self>) -> usize {
        let taken = |id: &str| self.open.iter().any(|tab| tab.id == id);
        let entry = &self.listed[of];
        let tab = if !taken(&entry.id) {
            OpenTab {
                id: entry.id.clone(),
                of,
                view: entry.view.clone(),
                app: entry.app.clone(),
            }
        } else {
            let mut named = (2..).map(|n| format!("{}-{n}", entry.id));
            let id = named.find(|id| !taken(id)).unwrap_or_default().into();
            let first = entry.app.clone();
            let app = first.map(|first| {
                let another = first.read(cx).another();
                cx.new(|_| another)
            });
            if let Some(app) = &app {
                self.watch_app(app, cx);
            }
            let view = match &app {
                Some(app) => app.clone().into(),
                None => self.listed[of].view.clone(),
            };
            OpenTab { id, of, view, app }
        };
        self.open.push(tab);
        cx.notify();
        self.open.len() - 1
    }

    fn save_tabs(&self) {
        let Some(store) = &self.tab_store else {
            return;
        };
        // The Preview and Data tabs show what they were handed in this run.
        let kept = |id: &str| ![crate::preview::PREVIEW_TAB, crate::data::DATA_TAB].contains(&id);
        store.save(&OpenTabs {
            apps: self
                .tabs()
                .map(|(_, tab)| self.listed[tab.of].id.to_string())
                .filter(|id| kept(id))
                .collect(),
        });
    }

    /// Close the tab with `id`, and unload its view of the app. When the
    /// tab was on screen, the one that takes its place on the strip is
    /// shown, or the last, or "No tabs open" after the last. `false` for a
    /// tab that is not open.
    pub fn close_tab(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let at = self.open.iter().position(|tab| tab.id == id);
        let Some(at) = at.filter(|&at| self.is_tab(at)) else {
            return false;
        };
        let from = self.selected_app().to_owned();
        let closed = self.open.remove(at);
        if self.open.is_empty() {
            self.open.push(no_tab(&self.listed));
        }
        self.save_tabs();
        // Before the next tab is shown: an app on its way out must not
        // count towards the cap on loaded apps, or another would go too.
        self.recent.retain(|id| *id != closed.id);
        if let Some(app) = &closed.app {
            app.update(cx, |app, cx| app.close(cx));
            // A view of its own is gone before it could say so.
            self.attention_changed(app, cx);
        }
        if at < self.selected {
            self.selected -= 1;
        } else if at == self.selected {
            // Settings, where it is on show, stays there.
            self.selected = at.min(self.open.len() - 1);
            self.strip_scroll.scroll_to_item(self.selected);
            self.shown_changed(&from, window, cx);
            // The closed tab's own focus went with it.
            if !self.settings.shown {
                self.focus_shown(window, cx);
            }
        }
        cx.notify();
        true
    }

    /// Close the tab on screen; Settings stays.
    pub fn close_shown_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs_on_show(window, cx) && !self.settings.shown && self.tab_open() {
            let id = self.open[self.selected].id.clone();
            self.close_tab(&id, window, cx);
        }
    }

    /// Show the tab after the one on screen, or before it with `back`,
    /// going round at the ends.
    pub fn step_tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tabs_on_show(window, cx) || !self.tab_open() {
            return;
        }
        let count = self.open.len();
        let next = self.selected + if back { count - 1 } else { 1 };
        self.select(next % count, window, cx);
    }

    /// Whether the keys reach the tabs: first run and a model install stand
    /// in for them, and a dialog or a drawer is answered first.
    fn tabs_on_show(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.first_run.is_none()
            && self.install.is_none()
            && !window.has_active_dialog(cx)
            && !window.has_active_drawer(cx)
    }

    /// The plus after the tabs: a menu of what can be opened, in the
    /// lineup's order. Picking an app opens a new tab of it; picking one
    /// this build does not have shows its placeholder.
    fn plus(&self, cx: &Context<Self>) -> impl IntoElement {
        let shell = cx.entity().downgrade();
        let apps = self.listed.iter().filter(|entry| entry.is_app());
        let apps: Vec<_> = apps
            .map(|entry| (entry.id.clone(), entry.title.clone(), entry.icon.clone()))
            .collect();
        let button = crate::bar::bar_button("new-tab-button", "New tab")
            .icon(Icon::from(ui::assets::IconName::Plus))
            .dropdown_menu(move |menu, _, _| {
                apps.iter().fold(menu, |menu, (id, title, icon)| {
                    let (shell, id) = (shell.clone(), id.clone());
                    let mut item = PopupMenuItem::new(title.clone())
                        .id(SharedString::from(format!("new-tab-{id}")))
                        .on_click(move |_, window, cx| {
                            let _ = shell.update(cx, |shell, cx| shell.new_tab(&id, window, cx));
                        });
                    if let Some(icon) = crate::view::catalog_icon(icon) {
                        item = item.icon(Icon::from(icon));
                    }
                    menu.item(item)
                })
            });
        // An app built without a tab, such as one loaded at the start, can
        // still ask for the person: the plus carries it.
        let tabless = (0..self.listed.len())
            .filter(|of| self.listed[*of].app.is_some())
            .filter(|of| !self.open.iter().any(|open| open.of == *of));
        let asked = tabless
            .map(|of| self.attention(of, cx))
            .fold(Attention::None, crate::strongest);
        let button = marked(asked, "new-tab", button);
        div().id("new-tab").test_support().child(button)
    }

    /// The strip of open tabs, with the plus after them, in the bar.
    pub(crate) fn strip(&self, cx: &Context<Self>) -> impl IntoElement {
        // "No tabs open" is never one, and is only there without them, so
        // the strip counts its own places and they are mapped to `open`.
        let places: Vec<usize> = self.tabs().map(|(at, _)| at).collect();
        let tabs = self.tabs().map(|(_, open)| {
            let (tab, id) = (&self.listed[open.of], open.id.clone());
            let icon = div()
                .id(SharedString::from(format!("tab-{id}")))
                .test_support();
            let icon = match crate::view::catalog_icon(&tab.icon) {
                Some(name) => icon.child(Icon::from(name).small()),
                // No such icon: the app's initial stands in.
                None => icon.child(tab.title.chars().take(1).collect::<String>()),
            };
            // What this tab's own view of its app asks for.
            let asked = open.app.as_ref().map(|app| app.read(cx).attention());
            let icon = marked(asked.unwrap_or(Attention::None), &id, icon);
            let shown = StripTab::new().aria_label(tab.title.clone()).child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(icon)
                    .child(tab.title.clone()),
            );
            let closes = id.clone();
            let close = Button::new(SharedString::from(format!("tab-close-button-{id}")))
                .ghost()
                .xsmall()
                .icon(Icon::from(ui::assets::IconName::Close))
                .tooltip("Close tab")
                .accessibility_label(format!("Close {}", tab.title))
                .on_click(cx.listener(move |shell, _, window, cx| {
                    // Or the tab under the button would be chosen.
                    cx.stop_propagation();
                    shell.close_tab(&closes, window, cx);
                }));
            shown.pr_1().suffix(
                div()
                    .id(SharedString::from(format!("tab-close-{id}")))
                    .test_support()
                    .child(close),
            )
        });
        let mut bar = TabBar::new("tab-strip-bar")
            .segmented()
            .track_scroll(&self.strip_scroll)
            .children(tabs)
            .on_click(cx.listener(move |shell, place: &usize, window, cx| {
                if let Some(&at) = places.get(*place) {
                    shell.select(at, window, cx);
                }
            }));
        // Settings stands in for every tab.
        let place = self.tabs().position(|(at, _)| at == self.selected);
        if let Some(place) = place.filter(|_| !self.settings.shown) {
            bar = bar.selected_index(place);
        }
        div()
            .id("tab-strip")
            .test_support()
            .size_full()
            .flex()
            .items_center()
            .gap_1()
            .child(div().min_w_0().child(bar))
            .child(self.plus(cx))
    }
}

/// `child` with a badge when `asked` asks for the person, findable as
/// `attention-<id>`; as it is otherwise.
fn marked(asked: Attention, id: &str, child: impl IntoElement) -> AnyElement {
    let badge = match asked {
        Attention::None | Attention::Count(0) => return child.into_any_element(),
        Attention::Count(n) => Badge::new().count(n as usize),
        _ => Badge::new().dot(),
    };
    div()
        .id(SharedString::from(format!("attention-{id}")))
        .test_support()
        .child(badge.child(child))
        .into_any_element()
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
