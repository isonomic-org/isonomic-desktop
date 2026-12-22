// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! About & updates: the versions, where updates stand (the same status the
//! rail's update button shows) with Restart to update once one is ready,
//! the legal pages, and help.
//!
//! Terms and the privacy policy ship with placeholder text, marked as
//! such, until the real text is given. What has no way to work yet (a
//! check started by hand, turning automatic checks off, a report started
//! by hand, the documentation's address) says so and why.

use std::rc::Rc;

use ui::base::h_flex;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::setting::{
    SettingField, SettingGroup, SettingItem, SettingPage, SettingsSelection,
};
use ui::component::{Disableable as _, Sizable as _};
use ui::extra::common::Tone;
use ui::extra::status_badge::StatusBadge;
use ui::{
    div, Entity, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, TestSupportExt as _,
};

use super::super::states::{self, Action};
use super::{engine, PageInputs};
use crate::updates::{UpdateStage, UpdateStatus};

pub const PAGE: &str = "about";

pub const VERSIONS: &str = "settings-about-versions";
pub const UPDATE_STATUS: &str = "settings-about-update-status";
pub const RELAUNCH: &str = "settings-about-relaunch";
pub const FIRST: &str = VERSIONS;

/// What a build without an update feed says.
pub const NOT_SET_UP: &str = "Updates are not set up in this build.";

/// Marks text that stands in until the real text is given.
pub const PLACEHOLDER: &str = "Placeholder text. The final text comes before release.";

/// The sub-pages, by key: title and what they say.
pub const SUB_PAGES: [(&str, &str, &str); 4] = [
    (
        "about/whats-new",
        "What\u{2019}s new",
        "Settings has General, Appearance, Engine and About & updates working. More pages come in \
the next versions.",
    ),
    ("about/terms", "Terms", PLACEHOLDER),
    ("about/privacy-policy", "Privacy policy", PLACEHOLDER),
    (
        "about/licences",
        "Licences",
        "Isonomic Desktop is free software: you can share and change it under the GNU General \
Public License, version 3 or later. The licences of what it bundles are under Acknowledgements.",
    ),
];

/// What About shows that the window, not Settings, knows.
#[derive(Clone, Default)]
pub struct AboutInputs {
    /// Whether this copy updates itself (a release with a feed).
    pub updates_on: bool,
    pub status: UpdateStatus,
    /// What "Restart to update" does.
    pub relaunch: Option<Action>,
    /// Opens the acknowledgements.
    pub acknowledgements: Option<Action>,
}

/// The status line and its word.
pub fn update_word(about: &AboutInputs) -> (&'static str, Tone, String) {
    if !about.updates_on {
        return ("Not set up", Tone::Neutral, NOT_SET_UP.into());
    }
    let version = &about.status.version;
    let (word, tone, line) = match about.status.stage {
        UpdateStage::None => (
            "Up to date",
            Tone::Success,
            "This is the latest version.".into(),
        ),
        UpdateStage::Available => (
            "Downloading",
            Tone::Info,
            format!("Version {version} is being downloaded and checked."),
        ),
        UpdateStage::Ready => (
            "Ready",
            Tone::Info,
            format!("Version {version} is ready. Restart Isonomic to use it."),
        ),
        UpdateStage::Relaunching => (
            "Restarting",
            Tone::Info,
            format!("Opening version {version}."),
        ),
    };
    match &about.status.problem {
        Some(problem) => (word, Tone::Warning, problem.clone()),
        None => (word, tone, line),
    }
}

/// The rows of the section `title`, or `None` when it is not About's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Version" => vec![
            engine::versions(VERSIONS, inputs),
            sub_page_link(&inputs.selection, 0),
        ],
        "Updates" => vec![
            status(&inputs.about),
            // The updater checks on its own schedule and has no way to be
            // turned off or asked now.
            states::not_available(
                "settings-about-auto-updates",
                "Check for updates automatically",
                "Isonomic always checks for updates. A switch for it needs an update to the updater.",
            ),
            states::not_available(
                "settings-about-check-now",
                "Check now",
                "Isonomic checks for updates every few hours. Checking by hand needs an update to the updater.",
            ),
            states::later(
                "settings-about-channel",
                "Release channel",
                "Comes in a later version.",
            ),
        ],
        "Legal" => vec![
            sub_page_link(&inputs.selection, 1),
            sub_page_link(&inputs.selection, 2),
            sub_page_link(&inputs.selection, 3),
            acknowledgements(&inputs.about),
        ],
        "Help" => vec![
            // Reports are made when something goes wrong; starting one by
            // hand needs a way in the report flow.
            states::not_available(
                "settings-about-report",
                "Report a problem",
                "Reports are made for you when something goes wrong. Starting one yourself comes in an update.",
            ),
            states::not_available(
                "settings-about-docs",
                "Open documentation",
                "The documentation\u{2019}s address is not set yet.",
            ),
        ],
        _ => return None,
    };
    Some(items)
}

/// The page with its sub-pages added.
pub fn with_sub_pages(mut page: SettingPage) -> SettingPage {
    for (key, title, text) in SUB_PAGES {
        let id = SharedString::from(format!("settings-{}", key.replace('/', "-")));
        let body = SettingItem::render(move |_, _, _| {
            div().id(id.clone()).test_support().w_full().child(text)
        });
        page = page.sub_page(
            SettingPage::new(title)
                .key(key)
                .group(SettingGroup::new().item(body)),
        );
    }
    page
}

fn sub_page_link(selection: &Entity<SettingsSelection>, ix: usize) -> SettingItem {
    let (key, title, _) = SUB_PAGES[ix];
    let selection = selection.clone();
    SettingItem::link(title, move |_, cx| {
        selection.update(cx, |selection, cx| selection.open_sub_page(key, cx));
    })
    .keywords([title])
}

fn status(about: &AboutInputs) -> SettingItem {
    let (word, tone, line) = update_word(about);
    let ready = about.updates_on && about.status.stage == UpdateStage::Ready;
    let relaunching = about.status.stage == UpdateStage::Relaunching;
    let relaunch = about.relaunch.clone();
    let field = SettingField::render(move |_, _, _| {
        let button = ready.then(|| relaunch.clone()).flatten().map(|act| {
            Button::new(RELAUNCH)
                .primary()
                .small()
                .label("Restart to update")
                .loading(relaunching)
                .disabled(relaunching)
                .on_click(move |_, window, cx| act(window, cx))
        });
        h_flex()
            .id(UPDATE_STATUS)
            .test_support()
            .gap_2()
            .items_center()
            .child(StatusBadge::new("settings-about-update-word", word).tone(tone))
            .children(button)
            .into_any_element()
    });
    SettingItem::new("Status", field)
        .description(SharedString::from(line))
        .keywords(["Updates", "Update", "Status"])
}

fn acknowledgements(about: &AboutInputs) -> SettingItem {
    match about.acknowledgements.clone() {
        Some(open) => SettingItem::link("Acknowledgements", move |window, cx| open(window, cx))
            .description("The licences of what Isonomic bundles.")
            .keywords(["Acknowledgements", "Licences"]),
        None => states::not_available(
            "settings-about-acknowledgements",
            "Acknowledgements",
            "This window was opened without them.",
        ),
    }
}

/// For tests: what the Restart to update button does, by itself.
pub fn relaunch_action(act: impl Fn(&mut ui::App) + 'static) -> Action {
    Rc::new(move |_, cx| act(cx))
}
