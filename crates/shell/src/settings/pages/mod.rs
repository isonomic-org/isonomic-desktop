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

pub mod account;

use std::rc::Rc;

use ui::component::setting::{SettingGroup, SettingItem, SettingPage, SettingsSelection};
use ui::Entity;

use super::icons;
use super::ids;
use super::nav::{self, Page};
use super::states;
use account::KitRow;

/// What the pages are drawn from: the state the view holds.
pub struct PageInputs {
    pub selection: Entity<SettingsSelection>,
    /// The engine was asked for and is not reachable.
    pub offline: bool,
    /// The recovery kit's row, once the engine is asked; `None` when
    /// Settings has no engine to ask.
    pub kit: Option<KitRow>,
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
    if !page.tabs.is_empty() {
        built = built.tabs(page.tabs.iter().copied());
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
            let item = section_item(page, title, copy == 0, inputs);
            let group = SettingGroup::new().title(*title).item(item);
            built = built.group(on_tab(page, tab, group));
        }
    }
    built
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
fn section_item(
    page: &'static Page,
    title: &'static str,
    searched: bool,
    inputs: &PageInputs,
) -> SettingItem {
    if let Some(item) = account::item(page.key, title, searched, inputs) {
        return item;
    }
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
