// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pages, built from the sidebar's map (`nav`) with the library's
//! settings parts. Each section is a group; a section whose rows are not
//! built yet says so. The recovery kit's row on Account is on the engine's
//! data.
//!
//! On a page with tabs a group sits on one tab, so a section shown on every
//! tab is one group on each; only the first carries the words search finds,
//! so a search lists it once.

pub mod about;
pub mod account;
pub mod account_signed_in;
pub mod advanced;
pub mod app_page;
pub mod appearance;
pub mod apps;
pub mod backups;
pub mod compute;
pub mod compute_list;
pub mod connection;
pub mod connectors;
pub mod devices;
pub mod dictionary;
pub mod engine;
pub mod general;
pub mod memory;
pub mod models;
pub mod models_available;
pub mod notifications;
pub mod privacy;
pub mod privacy_reports;
pub mod providers;
pub mod shortcuts;
pub mod skills;
pub mod storage;

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use isonomic_client::Live;
use ui::component::setting::{SettingGroup, SettingItem, SettingPage, SettingsSelection};
use ui::{Entity, WeakEntity};

use super::app_pages::InstalledApp;
use super::backup_ops::BackupData;
use super::compute_ops::ComputeState;
use super::data::{ConnectorsData, ModelsData};
use super::data_account::AccountData;
use super::data_privacy::{PrivacyData, Shortcut};
use super::dictionary_ops::DictionaryState;
use super::engine::SettingsEngine;
use super::files_ops::FilesOps;
use super::icons;
use super::ids;
use super::model::SettingsModel;
use super::nav::{self, Page};
use super::storage_ops::StorageData;
use super::{states, Settings};
use about::AboutInputs;
use account::KitRow;

/// What the pages are drawn from: the state the view holds.
pub struct PageInputs {
    pub selection: Entity<SettingsSelection>,
    /// The window's own settings.
    pub model: Entity<SettingsModel>,
    /// The view, for the pages' actions.
    pub view: WeakEntity<Settings>,
    /// What Settings asks the engine; `None` when it was given none.
    pub engine: Option<Arc<dyn SettingsEngine>>,
    /// The engine was asked for and is not reachable.
    pub offline: bool,
    /// What the engine last said about itself.
    pub live: Live,
    /// The recovery kit's row, once the engine is asked; `None` when
    /// Settings has no engine to ask.
    pub kit: Option<KitRow>,
    /// Draw what this version leaves out (`Settings::show_left_out`).
    pub left_out: bool,
    /// Actions on the engine under way, and how the last ones went.
    pub ops: EngineOps,
    /// Choosing where files are saved.
    pub files: FilesOps,
    /// Starting at login; `None` when this copy has no login item.
    pub login: Option<LoginRow>,
    /// What About shows from the window.
    pub about: AboutInputs,
    /// What Models shows from the engine.
    pub models: ModelsData,
    /// What Connectors shows from the engine.
    pub connectors: ConnectorsData,
    /// The apps in the window, in lineup order.
    pub apps: Vec<InstalledApp>,
    /// What Privacy & permissions shows.
    pub privacy: PrivacyData,
    /// The keys the window handles.
    pub shortcuts: Vec<Shortcut>,
    /// What Keyboard shortcuts' search holds.
    pub shortcut_search: String,
    /// Whether this window keeps problem reports.
    pub reports_kept: bool,
    /// What Account and Devices & sync show.
    pub account: AccountData,
    /// Signing out must wait until the recovery kit is saved.
    pub kit_guard: bool,
    /// What Dictionary shows.
    pub dictionary: DictionaryState,
    /// What Capsule & storage shows from the system.
    pub storage: StorageData,
    /// What Backups shows from the engine.
    pub backups: BackupData,
    /// The engine can delete all data on this computer.
    pub can_delete_all: bool,
    /// What is picked on Compute.
    pub compute: ComputeState,
}

/// Actions on the engine taken from the Engine page.
#[derive(Debug, Clone, Default)]
pub struct EngineOps {
    /// Services a Retry was sent for and not yet answered.
    pub retrying: BTreeSet<String>,
    /// The service whose Retry was refused, and the engine's words.
    pub retry_failed: Option<(String, String)>,
    pub restarting: bool,
    pub restart_failed: Option<String>,
    pub collecting: bool,
    /// Where the diagnostics went, or why they did not.
    pub diagnostics: Option<String>,
}

/// The login item, as the system last said.
#[derive(Debug, Clone, Default)]
pub struct LoginRow {
    /// `None` until the system has been asked.
    pub on: Option<bool>,
    /// A change was asked for and not yet answered.
    pub busy: bool,
    /// The system refused the last change, in its words.
    pub error: Option<String>,
}

/// Every page of the sidebar section `section`, built.
pub fn section_pages(section: &nav::Section, inputs: &PageInputs) -> Vec<SettingPage> {
    section
        .pages
        .iter()
        .map(|page| build(page, inputs))
        .collect()
}

/// One page.
pub fn build(page: &'static Page, inputs: &PageInputs) -> SettingPage {
    let mut built = SettingPage::new(page.title)
        .key(page.key)
        .icon(icons::icon(page.icon));
    match page.key {
        appearance::PAGE => built = built.description(appearance::LINE),
        privacy::PAGE => built = built.description(privacy::LINE),
        connectors::PAGE => built = built.description(connectors::LINE),
        _ => {}
    }
    if !page.tabs.is_empty() {
        built = built.tabs(page.tabs.iter().copied());
    }
    // A page with a Reset section of its own has no second reset in its
    // header.
    if page.sections.contains(&"Reset") {
        built = built.resettable(false);
    }
    let tabs = page.tabs.len().max(1);
    if page.engine && inputs.offline {
        for tab in 0..tabs {
            built = built.group(on_tab(
                page,
                tab,
                offline_group(page.key, &inputs.selection),
            ));
        }
    }
    for (ix, title) in page.sections.iter().enumerate() {
        let shown_on: Vec<usize> = match page.tab_of(ix) {
            Some(tab) => vec![tab],
            None => (0..tabs).collect(),
        };
        for (copy, tab) in shown_on.into_iter().enumerate() {
            let items = section_items(page, title, copy == 0, inputs);
            if items.is_empty() {
                // Nothing in this state: Account signed in or out.
                continue;
            }
            let mut group = SettingGroup::new().title(*title).items(items);
            if page.key == privacy::PAGE && *title == privacy::APPS {
                group = group.description(privacy::BY_APP);
            }
            built = built.group(on_tab(page, tab, group));
        }
    }
    if page.key == about::PAGE {
        built = about::with_sub_pages(built);
    }
    if page.key == connectors::PAGE {
        built = built.sub_page(connection::sub_page(inputs));
    }
    if page.key == privacy::PAGE {
        built = privacy::with_sub_pages(built, inputs);
    }
    if page.key == storage::PAGE {
        built = built.sub_page(storage::sub_page(inputs));
    }
    built
}

/// The id of something on the first section of `page`, on its first tab.
pub fn first_id(page: &Page) -> String {
    match page.key {
        general::PAGE => ids::control(page.key, general::FIRST).into(),
        appearance::PAGE => ids::control(page.key, appearance::FIRST).into(),
        engine::PAGE => ids::control(page.key, engine::FIRST).into(),
        about::PAGE => ids::control(page.key, about::FIRST).into(),
        models::PAGE => ids::section(page.key, "Installed").into(),
        connectors::PAGE => ids::section(page.key, "Connected").into(),
        notifications::PAGE => ids::control(page.key, notifications::FIRST).into(),
        shortcuts::PAGE => ids::section(page.key, "Shortcuts").into(),
        privacy::PAGE => ids::control(page.key, privacy::FIRST).into(),
        advanced::PAGE => ids::control(page.key, advanced::FIRST).into(),
        apps::PAGE => ids::section(page.key, "Installed").into(),
        account::PAGE => ids::control(page.key, "local-id").into(),
        devices::PAGE => ids::control(page.key, devices::FIRST).into(),
        memory::PAGE => ids::control(page.key, memory::FIRST).into(),
        skills::PAGE => ids::control(page.key, skills::FIRST).into(),
        dictionary::PAGE => ids::control(page.key, dictionary::FIRST).into(),
        storage::PAGE => ids::control(page.key, storage::FIRST).into(),
        backups::PAGE => ids::control(page.key, backups::FIRST).into(),
        compute::PAGE => ids::control(page.key, compute::FIRST).into(),
        key => ids::section(key, page.sections[0]).into(),
    }
}

fn on_tab(page: &Page, tab: usize, group: SettingGroup) -> SettingGroup {
    if page.tabs.is_empty() {
        group
    } else {
        group.tab(tab)
    }
}

/// The banner on a page that needs the engine while it is not running.
fn offline_group(key: &'static str, selection: &Entity<SettingsSelection>) -> SettingGroup {
    let selection = selection.clone();
    let open: states::Action = Rc::new(move |_, cx| {
        selection.update(cx, |selection, cx| selection.select_page_key("engine", cx));
    });
    SettingGroup::new().item(SettingItem::render(move |_, _, _| {
        states::offline(key, Rc::clone(&open))
    }))
}

/// What the section `title` of `page` holds. `searched` is false for the
/// copies of a section on a page's later tabs.
fn section_items(
    page: &'static Page,
    title: &'static str,
    searched: bool,
    inputs: &PageInputs,
) -> Vec<SettingItem> {
    let built = match page.key {
        general::PAGE => general::items(title, inputs),
        appearance::PAGE => appearance::items(title, &inputs.model),
        engine::PAGE => engine::items(title, inputs),
        about::PAGE => about::items(title, inputs),
        models::PAGE => models::items(title, inputs),
        connectors::PAGE => connectors::items(title, inputs),
        notifications::PAGE => notifications::items(title, inputs),
        shortcuts::PAGE => shortcuts::items(title, searched, inputs),
        privacy::PAGE => privacy::items(title, inputs),
        apps::PAGE => apps::items(title, inputs),
        advanced::PAGE => advanced::items(title, inputs),
        account::PAGE => account::items(title, inputs),
        devices::PAGE => devices::items(title, inputs),
        memory::PAGE => memory::items(title, inputs),
        skills::PAGE => skills::items(title, inputs),
        dictionary::PAGE => dictionary::items(title, inputs),
        storage::PAGE => storage::items(title, inputs),
        backups::PAGE => backups::items(title, inputs),
        compute::PAGE => compute::items(title, inputs),
        _ => None,
    };
    if let Some(mut items) = built {
        // Rows for a later version are left out, as the design has no
        // such rows; only their tests draw them.
        if !inputs.left_out {
            items.retain(|item| !states::is_placeholder(item));
        }
        // The search finds a section by its title: every row of it.
        return match searched {
            true => items
                .into_iter()
                .map(|item| found_by(item, title))
                .collect(),
            false => items,
        };
    }
    vec![section_item(page, title, searched, inputs)]
}

/// `item`, which the search also finds by `word`.
fn found_by(mut item: SettingItem, word: &'static str) -> SettingItem {
    match &mut item {
        SettingItem::Item { keywords, .. }
        | SettingItem::Element { keywords, .. }
        | SettingItem::Link { keywords, .. } => keywords.push(word.into()),
    }
    item
}

fn section_item(
    page: &'static Page,
    title: &'static str,
    searched: bool,
    _inputs: &PageInputs,
) -> SettingItem {
    let id = ids::section(page.key, title);
    let item = SettingItem::render(move |_, _, _| states::not_built(id.clone()));
    if searched {
        item.keywords([page.title, title])
    } else {
        item
    }
}

/// `"Language & region"` as `language-region`: for element ids.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    for word in title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(&word.to_lowercase());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_words_and_dashes() {
        assert_eq!(slug("Language & region"), "language-region");
        assert_eq!(
            slug("This computer\u{2019}s identity"),
            "this-computer-s-identity"
        );
        assert_eq!(slug("Privacy & performance"), "privacy-performance");
    }
}
