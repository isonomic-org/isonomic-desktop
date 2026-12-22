// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Advanced: developer tools, the network Isonomic uses, and putting every
//! window setting back to its default. A note at the top says these are
//! for people who know what they change.

use std::rc::Rc;

use ui::component::alert::Alert;
use ui::component::button::Button;
use ui::component::description_list::DescriptionList;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::Sizable as _;
use ui::{App, Entity};

use super::super::dialogs::confirm;
use super::super::model::SettingsModel;
use super::super::{ids, states};
use super::connectors::DEVELOPER_TABS;
use super::general::switch;
use super::{appearance, PageInputs};

pub const PAGE: &str = "advanced";

/// The control first on the page, for tests.
pub const FIRST: &str = "note";

/// Said at the top of the page.
pub const NOTE: &str = "These settings are for people who know what they change.";

/// Said where the network would be named, until there is one.
pub const NO_NETWORK: &str = "No network yet";

/// What Reset all settings says it does.
pub const RESET_SAYS: &str = "Puts every setting of this window back to its default. \
     Your chats, files, memory, dictionary, models, connections and account are not touched.";

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Developer" => vec![
            SettingItem::render(|_, _, _| {
                states::findable(ids::control(PAGE, FIRST), Alert::warning("note", NOTE))
            })
            .keywords(["Advanced", "Developer"]),
            switch(
                &inputs.model,
                "Show developer tabs",
                "Adds the Preview and Data tabs to the rail, and lets you add a local tool \
                 server. Takes effect the next time Isonomic opens.",
                DEVELOPER_TABS,
                false,
            )
            .keywords(["Show developer tabs", "Preview", "Data", "Advanced"]),
            local_server(inputs),
        ],
        "Local API" => vec![states::later(
            ids::control(PAGE, "local-api"),
            "Local API",
            "Comes in a later version.",
        )],
        "Catalogs" => vec![states::later(
            ids::control(PAGE, "catalog-updates"),
            "Check for new models and connectors without an app update",
            "Comes in a later version.",
        )],
        "Network" => vec![
            network(),
            states::later(
                ids::control(PAGE, "own-chain-endpoints"),
                "Use my own chain endpoints",
                "Comes in a later version.",
            ),
            states::later(
                ids::control(PAGE, "proxy"),
                "Proxy",
                "Comes in a later version.",
            ),
        ],
        "Model tuning" => vec![states::later(
            ids::control(PAGE, "model-tuning"),
            "Processor threads, graphics layers and context size",
            "Comes in a later version.",
        )],
        "Reset" => vec![reset(inputs)],
        _ => return None,
    };
    Some(items)
}

/// A link to Connectors' Custom tab, where a local server is added.
fn local_server(inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        Button::new(ids::control(PAGE, "local-tool-server"))
            .label("Open Custom connectors")
            .small()
            .outline()
            .on_click(move |_, _, cx| {
                let _ = view.update(cx, |view, cx| view.open_custom_connectors(cx));
            })
    });
    SettingItem::new("Add a local tool server", field)
        .description(
            "A server that runs on this computer outside a sandbox. Offered while developer \
             tabs are on.",
        )
        .keywords(["Add a local tool server", "Advanced", "Developer"])
}

/// The chain network in use: none yet.
fn network() -> SettingItem {
    let field = SettingField::render(|_, _, _| {
        states::findable(
            ids::control(PAGE, "network"),
            DescriptionList::new()
                .columns(1)
                .item("Network in use", NO_NETWORK, 1)
                .item("Last reached", "Never", 1),
        )
    });
    SettingItem::new("Isonomic network", field)
        .description("The network your account lives on, once you have one.")
        .keywords(["Network", "Advanced"])
}

fn reset(inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        Button::new(ids::control(PAGE, "reset"))
            .label("Reset all settings")
            .small()
            .outline()
            .on_click(move |_, window, cx| {
                let view = view.clone();
                confirm::open(
                    ids::control(PAGE, "reset-dialog"),
                    "Reset all settings?",
                    RESET_SAYS,
                    "Reset",
                    Rc::new(move |_, cx| {
                        let _ = view.update(cx, |view, cx| view.reset_all(cx));
                    }),
                    window,
                    cx,
                );
            })
    });
    SettingItem::new("Reset all settings", field)
        .description(RESET_SAYS)
        .keywords(["Reset all settings", "Advanced"])
}

/// After every window setting is put back: the default look applies at
/// once.
pub fn after_reset(model: &Entity<SettingsModel>, cx: &mut App) {
    appearance::apply(model, cx);
}
