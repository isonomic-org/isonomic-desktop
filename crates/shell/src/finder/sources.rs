// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the search box can find: the apps in the lineup, the pages and
//! sections of Settings, and the window's commands.

use find::{Candidate, ItemKey};
use ui::{App, SharedString};

use super::open::Target;
use crate::settings::app_pages::{self, InstalledApp};
use crate::settings::data_privacy::{FILES_KIT, WEB_KIT};
use crate::settings::pages::slug;
use crate::settings::{nav, APPS};
use crate::Shell;

/// What sort of thing an [`Item`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    App,
    Setting,
    Command,
    /// A session of an app: a chat.
    Session,
}

/// Something the box can show.
pub(crate) struct Item {
    pub candidate: Candidate,
    pub kind: Kind,
    /// The icon's name in the library's catalog.
    pub icon: SharedString,
    /// Said beside the title: where it belongs, or what it is.
    pub note: SharedString,
    /// A command's own key.
    pub keys: Option<&'static str>,
    /// Offered before anything is typed.
    pub suggested: bool,
    pub target: Target,
}

/// The source of an app.
pub(super) const APP: &str = "app";
/// The source of a page or section of Settings.
const SETTING: &str = "setting";

/// Other names of the pages of Settings, by the page's key.
const WORDS: &[(&str, &[&str])] = &[
    ("general", &["preferences", "options", "start at login"]),
    (
        "appearance",
        &["dark mode", "light mode", "theme", "font size", "text size"],
    ),
    ("keyboard-shortcuts", &["hotkeys", "key bindings"]),
    ("notifications", &["alerts", "badges"]),
    ("account", &["sign in", "log in", "email", "wallet"]),
    (
        "models",
        &["api key", "provider", "local ai", "download a model"],
    ),
    ("compute", &["gpu", "graphics", "speed"]),
    ("connectors", &["integrations", "plugins"]),
    ("privacy", &["security", "approvals"]),
    ("storage", &["delete my data", "disk", "free space"]),
    ("backups", &["snapshot", "restore"]),
    ("about", &["version", "update", "licence", "license"]),
];

fn item(
    source: &str,
    id: impl Into<String>,
    title: impl Into<String>,
    words: &[&str],
) -> Candidate {
    Candidate {
        key: ItemKey::new(source, id),
        title: title.into(),
        words: words.iter().map(|word| (*word).to_owned()).collect(),
        home: None,
        changed: None,
    }
}

/// The key of the app or place with `id`.
pub(crate) fn app_key(id: &str) -> ItemKey {
    ItemKey::new(APP, id)
}

/// The key of the Settings page called `page`.
fn page_key(page: &str) -> ItemKey {
    ItemKey::new(SETTING, page)
}

/// What is opened with `key`: the page, for a section of one.
pub(super) fn whole(key: ItemKey) -> ItemKey {
    // The slash in the key of an app's page is not a section's.
    if app_pages::app_of(&key.id).is_some() {
        return key;
    }
    match key.id.split_once('/') {
        Some((page, _)) if key.source == SETTING => page_key(page),
        _ => key,
    }
}

/// Everything there is to find now: the apps in lineup order, Settings where
/// it is offered, then the window's commands.
pub(super) fn all(shell: &Shell, cx: &App) -> Vec<Item> {
    let mut all = apps(shell);
    if shell.settings.offered() {
        all.extend(settings());
        if let Some(list) = shell.settings.apps() {
            all.extend(list.read(cx).paged().map(app_settings));
        }
    }
    all.extend(commands(shell));
    all
}

/// What is on screen behind the box.
pub(crate) fn on_screen(shell: &Shell, cx: &App) -> ItemKey {
    match shell.settings() {
        Some(settings) => page_key(&settings.read(cx).page_key(cx)),
        None => app_key(shell.selected_app()),
    }
}

/// The lineup, so an app that only has its place here is in it too.
fn apps(shell: &Shell) -> Vec<Item> {
    // Not "No tabs open", which is first and is not a tab.
    let listed = shell
        .listed
        .iter()
        .enumerate()
        .filter(|(at, _)| crate::tabs::names_a_tab(*at))
        .map(|(at, tab)| Item {
            candidate: Candidate {
                key: app_key(&tab.id),
                ..item(APP, "", tab.title.as_ref(), &[])
            },
            kind: Kind::App,
            icon: tab.icon.clone(),
            note: if shell.last_shown(at).is_some() {
                "Open".into()
            } else {
                "App".into()
            },
            keys: None,
            suggested: false,
            target: Target::Tab(tab.id.clone()),
        });
    listed.collect()
}

/// Each page, and each section of it that has a name of its own. A section
/// opens its page, on the tab it is on.
fn settings() -> Vec<Item> {
    let mut found = Vec::new();
    for page in nav::pages() {
        let row = |candidate, note: &'static str, tab| Item {
            candidate,
            kind: Kind::Setting,
            icon: page.icon.into(),
            note: note.into(),
            keys: None,
            suggested: false,
            target: Target::Page(page.key.into(), tab),
        };
        let words = WORDS.iter().find(|(key, _)| *key == page.key);
        let words = words.map_or(&[][..], |(_, words)| words);
        found.push(row(
            item(SETTING, page.key, page.title, words),
            "Settings",
            None,
        ));
        for (at, title) in page.sections.iter().enumerate() {
            if *title == page.title {
                continue;
            }
            let tab = page.on_tab.get(at).copied().flatten();
            let id = format!("{}/{}", page.key, slug(title));
            found.push(row(item(SETTING, id, *title, &[]), page.title, tab));
        }
    }
    found
}

/// The page of `app`, by the app's name.
fn app_settings(app: &InstalledApp) -> Item {
    let title = format!("{} settings", app.name);
    let mut words = Vec::new();
    words.extend(app.has_permissions().then_some("approvals"));
    words.extend(app.names_kit(FILES_KIT).then_some("folders"));
    words.extend(app.names_kit(WEB_KIT).then_some("web access"));
    Item {
        candidate: item(SETTING, app.key(), title, &words),
        kind: Kind::Setting,
        icon: app.icon.clone().into(),
        note: APPS.into(),
        keys: None,
        suggested: false,
        target: Target::Page(app.key().into(), None),
    }
}

fn commands(shell: &Shell) -> Vec<Item> {
    let offered = shell.settings.offered();
    let commands = shell.finder.commands.iter();
    let commands = commands.filter(|command| offered || !command.in_settings);
    let listed = commands.map(|command| Item {
        candidate: item("command", slug(command.name), command.name, command.words),
        kind: Kind::Command,
        icon: command.icon.into(),
        note: "Command".into(),
        keys: command.keys,
        suggested: command.suggested,
        target: Target::Command(command.action.boxed_clone()),
    });
    listed.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_names_are_of_pages_there_are() {
        for (key, _) in WORDS {
            assert!(nav::pages().any(|page| page.key == *key), "no page {key}");
        }
    }

    #[test]
    fn no_two_rows_of_settings_have_one_key() {
        let mut keys: Vec<_> = settings().into_iter().map(|i| i.candidate.key).collect();
        let all = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), all);
    }
}
