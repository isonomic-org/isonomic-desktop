// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! General: how the window starts, stays and closes. Every value is the
//! window's own, kept in the settings model; none needs the engine.
//!
//! The rows keep their values now. The parts of the window that act on
//! them (the login item, the menu bar, closing and quitting) read them in
//! their own changes, listed in `docs/PROGRESS.md`.

use serde_json::Value;
use ui::component::setting::{SettingField, SettingItem};
use ui::{Entity, SharedString};

use super::super::model::SettingsModel;
use super::super::states;

pub const PAGE: &str = "general";

pub const START_AT_LOGIN: &str = "general.start_at_login";
pub const MENU_BAR: &str = "general.menu_bar";
pub const KEEP_RUNNING: &str = "general.keep_running";
pub const CONFIRM_QUIT: &str = "general.confirm_quit";
pub const OPEN_ON: &str = "general.open_on";

/// Where the window opens: Home, or the app used last.
pub const OPEN_ON_CHOICES: [(&str, &str); 2] = [("home", "Home"), ("last", "The last app used")];

/// The rows of the section `title`, or `None` when it is not General's.
pub fn items(title: &str, model: &Entity<SettingsModel>) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Startup" => vec![
            switch(
                model,
                "Start Isonomic at login",
                "Opens when you sign in to this computer.",
                START_AT_LOGIN,
                false,
            ),
            switch(
                model,
                "Show Isonomic in the menu bar",
                "Keeps an icon in the menu bar while Isonomic runs.",
                MENU_BAR,
                true,
            ),
        ],
        "Window" => vec![
            switch(
                model,
                "Keep Isonomic running when the window is closed",
                "Apps and tasks carry on after the window closes.",
                KEEP_RUNNING,
                true,
            ),
            switch(
                model,
                "Confirm before quitting",
                "Asks before Isonomic quits.",
                CONFIRM_QUIT,
                false,
            ),
            open_on(model),
            states::later(
                "settings-general-apps-loaded",
                "Apps kept loaded at once",
                "Comes in a later version.",
            ),
        ],
        "Language & region" => vec![
            language(),
            states::later(
                "settings-general-time-format",
                "Time format",
                "Comes in a later version.",
            ),
            states::later(
                "settings-general-first-day",
                "First day of the week",
                "Comes in a later version.",
            ),
        ],
        // The folder picker needs a system dialog the window does not
        // open from Settings yet.
        "Files" => vec![states::not_available(
            "settings-general-files-folder",
            "Where apps save files",
            "This needs a folder picker in Settings.",
        )],
        "Power" => vec![states::later(
            "settings-general-keep-awake",
            "Keep this computer awake while a task runs",
            "Comes in a later version.",
        )],
        _ => return None,
    };
    Some(items)
}

/// A switch kept in the model under `field`.
pub fn switch(
    model: &Entity<SettingsModel>,
    title: &'static str,
    description: &'static str,
    field: &'static str,
    default: bool,
) -> SettingItem {
    let read = model.clone();
    let write = model.clone();
    let field_ui = SettingField::switch(
        move |cx| read.read(cx).flag(field, default),
        move |on, cx| {
            write.update(cx, |model, cx| model.set(field, Value::Bool(on), cx));
        },
    )
    .default_value(default);
    SettingItem::new(title, field_ui)
        .description(description)
        .keywords([title])
}

fn open_on(model: &Entity<SettingsModel>) -> SettingItem {
    let read = model.clone();
    let write = model.clone();
    let options = OPEN_ON_CHOICES
        .iter()
        .map(|(value, label)| (SharedString::from(*value), SharedString::from(*label)))
        .collect();
    let field = SettingField::dropdown(
        options,
        move |cx| SharedString::from(read.read(cx).text(OPEN_ON, "home").to_string()),
        move |value, cx| {
            write.update(cx, |model, cx| {
                model.set(OPEN_ON, Value::String(value.to_string()), cx)
            });
        },
    )
    .default_value(SharedString::from("home"));
    SettingItem::new("Open on", field)
        .description("What the window shows when it opens.")
        .keywords(["Open on", "Home"])
}

/// One language in this version: shown, not changeable.
fn language() -> SettingItem {
    let field = SettingField::dropdown(
        vec![(SharedString::from("en"), SharedString::from("English"))],
        |_| SharedString::from("en"),
        |_, _| {},
    );
    SettingItem::new("Language", field)
        .description("More languages come later.")
        .disabled(true)
        .keywords(["Language"])
}
