// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Advanced: developer tools, and putting every window setting back to
//! its default.

use std::rc::Rc;
use ui::component::button::ButtonVariant;

use ui::component::button::Button;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::Sizable as _;
use ui::{App, Entity};

use super::super::dialogs::confirm;
use super::super::ids;
use super::super::model::SettingsModel;
use super::connectors::DEVELOPER_TABS;
use super::general::switch;
use super::{appearance, PageInputs};

pub const PAGE: &str = "advanced";

/// A control in the first section, for tests: the switch has no id.
pub const FIRST: &str = "local-tool-server";

/// What Reset all settings says it does.
pub const RESET_SAYS: &str = "Puts every setting of this window back to its default. \
     Your chats, files, memory, dictionary, models, connections and account are not touched.";

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Developer" => vec![
            switch(
                &inputs.model,
                "Show developer tabs",
                "Adds the Preview and Data tabs the next time Isonomic opens.",
                DEVELOPER_TABS,
                false,
            )
            .keywords(["Show developer tabs", "Preview", "Data", "Advanced"]),
            local_server(inputs),
        ],
        "Reset" => vec![reset(inputs)],
        _ => return None,
    };
    Some(items)
}

/// A link to Connectors' Catalog tab, where a local server is added.
fn local_server(inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        Button::new(ids::control(PAGE, FIRST))
            .label("Open Custom connectors")
            .small()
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

fn reset(inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        confirm::reset_button(
            ids::control(PAGE, "reset"),
            ids::control(PAGE, "reset-dialog"),
            ButtonVariant::Danger,
            "Reset all settings?",
            RESET_SAYS,
            Rc::new(move |_, cx| {
                let _ = view.update(cx, |view, cx| view.reset_all(cx));
            }),
        )
    });
    SettingItem::new("Reset all settings", field)
        .description("Puts every setting of this window back to its default.")
        .keywords(["Reset all settings", "Reset", "Advanced"])
}

/// After every window setting is put back: the default look applies at
/// once.
pub fn after_reset(model: &Entity<SettingsModel>, cx: &mut App) {
    appearance::apply(model, cx);
}
