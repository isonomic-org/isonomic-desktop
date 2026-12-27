// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The open tabs: the strip above the tab on screen, and what is kept of
//! it between runs.
//!
//! The rail lists what can be opened; the strip lists what is open. Home
//! is always the first tab and stays. An app can have any number of tabs,
//! and each is built on its own, so what is done in one does not show in
//! another. The rail goes to the tab of an app that was shown last; the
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
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::key_hint::KeyHint;
use ui::component::menu::{DropdownMenu as _, PopupMenuItem};
use ui::component::tab::{Tab as StripTab, TabBar};
use ui::component::{Disableable as _, Icon, Sizable as _, WindowExt as _};
use ui::{
    div, AnyView, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    Keystroke, ParentElement as _, SharedString, Styled as _, TestSupportExt as _, Window,
};

use crate::apps::{AppHost, AppTab, Entry, Place, Placeholder};
use crate::{Listed, Shell};

/// An open tab.
pub(crate) struct OpenTab {
    /// Names the tab while it is open: the app's id for the app's first
    /// tab, then the id with the lowest number that is free (`…chat-2`).
    pub(crate) id: SharedString,
    /// What it is a tab of, by its place in what the rail lists.
    pub(crate) of: usize,
    pub(crate) view: AnyView,
    /// Set for an app's tab: this tab's own view of the app.
    pub(crate) app: Option<Entity<AppTab>>,
}

/// The open tabs, left to right, without Home: what is kept between runs.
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

impl Shell {
    /// What the app listed at `of` asks for, in any of its tabs:
    /// the highest count, or else a dot.
    pub(crate) fn attention(&self, of: usize, cx: &Context<Self>) -> Attention {
        let more = self.more_views().filter(|(tab, _)| tab.of == of);
        let views = self.listed[of].app.iter().chain(more.map(|(_, app)| app));
        let asked = views.map(|app| match app.read(cx).attention() {
            Attention::Count(0) => Attention::None,
            asked => asked,
        });
        asked.fold(Attention::None, |all, asked| match (all, asked) {
            (Attention::Count(a), Attention::Count(b)) => Attention::Count(a.max(b)),
            (Attention::Count(n), _) | (_, Attention::Count(n)) => Attention::Count(n),
            (Attention::Dot, _) | (_, Attention::Dot) => Attention::Dot,
            _ => Attention::None,
        })
    }

    /// Every view of an app the window holds, by the id of the tab that
    /// shows it: the first of each app, open or not, then the others.
    pub(crate) fn app_views(&self) -> Vec<(SharedString, Entity<AppTab>)> {
        let first = self
            .listed
            .iter()
            .filter_map(|e| Some((e.id.clone(), e.app.clone()?)));
        let more = self
            .more_views()
            .map(|(tab, app)| (tab.id.clone(), app.clone()));
        first.chain(more).collect()
    }

    /// The open tabs with a view of an app other than its first.
    pub(crate) fn more_views(&self) -> impl Iterator<Item = (&OpenTab, &Entity<AppTab>)> {
        self.open.iter().filter_map(|tab| {
            let app = tab.app.as_ref()?;
            let first = self.listed[tab.of].app.as_ref();
            (first != Some(app)).then_some((tab, app))
        })
    }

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
        let named = |entry: &&Listed| ids.iter().any(|id| entry.id == id.as_str());
        for entry in self.listed.iter().filter(named) {
            if let Some(app) = &entry.app {
                app.update(cx, |app, cx| app.load_at_start(window, cx));
            }
        }
    }

    /// Put a placeholder on the rail for an app this build does not have.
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
    /// Called once the rail is filled: a tab of an app that is not on it
    /// is dropped. Home stays on screen, and an app is built only when its
    /// tab is chosen.
    pub fn keep_tabs_in(&mut self, store: Arc<dyn TabStore>, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    /// The ids of the open tabs, left to right.
    pub fn open_tabs(&self) -> Vec<&str> {
        self.open.iter().map(|tab| tab.id.as_ref()).collect()
    }

    /// The open tab of what the rail lists at `of` that was shown last;
    /// of tabs not shown since the start, the rightmost.
    pub(crate) fn last_shown(&self, of: usize) -> Option<usize> {
        let tabs = self.open.iter().enumerate().filter(|(_, tab)| tab.of == of);
        let when = |tab: &OpenTab| self.recent.iter().position(|id| *id == tab.id);
        tabs.max_by_key(|(at, tab)| (*at == self.selected, when(tab)))
            .map(|(at, _)| at)
    }

    /// The tab to go to for what the rail lists at `of`: the one shown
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
    /// whether or not the app has one. What can only be once, such as Home
    /// or a placeholder, is shown. `false` if the rail has nothing of that name.
    pub fn new_tab(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(of) = self.listed.iter().position(|entry| entry.id == id) else {
            return false;
        };
        // A placeholder, like Home, is there once.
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

    /// Add a tab at the end. The first of an app shows the view the rail
    /// holds, which may be built already; each other has a view of its own.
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
                .open
                .iter()
                .skip(1)
                .map(|tab| self.listed[tab.of].id.to_string())
                .filter(|id| kept(id))
                .collect(),
        });
    }

    /// Close the tab with `id`, and unload its view of the app. When the
    /// tab was on screen, the one that takes its place on the strip is
    /// shown, or the last. `false` for Home, which stays, and for a tab
    /// that is not open.
    pub fn close_tab(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let at = self.open.iter().position(|tab| tab.id == id);
        let Some(at) = at.filter(|&at| at > 0) else {
            return false;
        };
        let from = self.selected_app().to_owned();
        let closed = self.open.remove(at);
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

    /// Close the tab on screen; Home and Settings stay.
    pub fn close_shown_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs_on_show(window, cx) && !self.settings.shown {
            let id = self.open[self.selected].id.clone();
            self.close_tab(&id, window, cx);
        }
    }

    /// Show the tab after the one on screen, or before it with `back`,
    /// going round at the ends.
    pub fn step_tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tabs_on_show(window, cx) {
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
    /// rail's order, of the apps this build has. Picking one opens a new
    /// tab of it.
    fn plus(&self, cx: &Context<Self>) -> impl IntoElement {
        let shell = cx.entity().downgrade();
        let apps = self.listed.iter().filter(|entry| entry.app.is_some());
        let apps: Vec<_> = apps
            .map(|entry| (entry.id.clone(), entry.title.clone(), entry.icon.clone()))
            .collect();
        let button = Button::new("new-tab-button")
            .ghost()
            .small()
            .icon(Icon::from(ui::assets::IconName::Plus))
            .tooltip("New tab")
            .accessibility_label("New tab")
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
        div().id("new-tab").test_support().child(button)
    }

    /// The strip of open tabs.
    pub(crate) fn strip(&self, cx: &Context<Self>) -> impl IntoElement {
        let tabs = self.open.iter().enumerate().map(|(at, open)| {
            let (tab, id) = (&self.listed[open.of], open.id.clone());
            let icon = div()
                .id(SharedString::from(format!("tab-{id}")))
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
            .track_scroll(&self.strip_scroll)
            .children(tabs)
            .on_click(cx.listener(|shell, at: &usize, window, cx| {
                shell.select(*at, window, cx);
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
        if !self.settings.shown {
            bar = bar.selected_index(self.selected);
        }
        div()
            .id("tab-strip")
            .test_support()
            .w_full()
            .flex_shrink_0()
            .child(bar.last_empty_space(self.plus(cx)).suffix(search))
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
