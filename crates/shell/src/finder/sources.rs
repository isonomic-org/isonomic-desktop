// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the search box can find: the apps on the rail, the pages and
//! sections of Settings, and the window's commands.

use find::{Candidate, ItemKey};
use ui::{App, SharedString};

use super::open::Target;
use crate::settings::app_pages::{self, AppPage};
use crate::settings::pages::app_page::row_name;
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
    // An app's page has its app in its key (`app/<id>`), then the row.
    let own = key.id.strip_prefix("app/").map(|rest| rest.split_once('/'));
    match own.unwrap_or_else(|| key.id.split_once('/')) {
        Some((app, _)) if key.source == SETTING && own.is_some() => page_key(&app_pages::key(app)),
        Some((page, _)) if key.source == SETTING => page_key(page),
        _ => key,
    }
}

/// Everything there is to find now: the apps in rail order, Settings where
/// it is offered, then the window's commands.
pub(super) fn all(shell: &Shell, cx: &App) -> Vec<Item> {
    let mut all = apps(shell);
    if shell.settings.offered() {
        all.extend(settings());
        all.extend(app_settings(&shell.app_pages(cx)));
    }
    all.extend(commands(shell));
    all
}

/// What is on screen behind the box.
pub(crate) fn on_screen(shell: &Shell, cx: &App) -> ItemKey {
    match shell.settings() {
        Some(settings) => page_key(&settings.read(cx).page_key(cx)),
        None => app_key(shell.selected_tab()),
    }
}

/// The rail, so an app that only has its place here is in it too.
fn apps(shell: &Shell) -> Vec<Item> {
    let listed = shell.tabs.iter().enumerate().map(|(at, tab)| Item {
        candidate: Candidate {
            key: app_key(&tab.id),
            ..item(APP, "", tab.title.as_ref(), &[])
        },
        kind: Kind::App,
        icon: tab.icon.clone(),
        // Home is always open.
        note: if at > 0 && shell.open.contains(&at) {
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

/// Each app's page and each row of it, whether or not the app is built.
/// The rows that lead to a general page are left out: the page itself is
/// found.
fn app_settings(pages: &[AppPage]) -> Vec<Item> {
    let mut found = Vec::new();
    for app in pages {
        let row = |candidate, note: String| Item {
            candidate,
            kind: Kind::Setting,
            icon: app.icon.clone(),
            note: note.into(),
            keys: None,
            suggested: false,
            target: Target::Page(app.key().into(), None),
        };
        let title = format!("{} settings", app.name);
        found.push(row(item(SETTING, app.key(), title, &[]), APPS.into()));
        for group in app.page.iter().flat_map(|page| page.all_groups()) {
            let place = format!("{APPS} / {} / {}", app.name, group.title);
            let mut rows: Vec<_> = group.rows.iter().collect();
            while let Some(one) = rows.pop() {
                rows.extend(one.inner());
                let id = format!("{}/{}", app.key(), slug(row_name(one)));
                let words = one.setting().map_or(&[][..], |setting| setting.words());
                found.push(row(item(SETTING, id, one.title(), words), place.clone()));
            }
        }
    }
    found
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
