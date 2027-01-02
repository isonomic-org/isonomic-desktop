// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! General: how the window starts, stays and closes. Every value is the
//! window's own, kept in the settings model; none needs the engine.
//!
//! Closing the window, quitting and the menu bar icon act on these values
//! in the window itself. Starting at login is the system's login item, the one onboarding and
//! the menu bar turn on and off: the system is the truth, read back each
//! time Settings is shown, and the model keeps what it last said.

use serde_json::Value;
use ui::component::button::Button;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::{Disableable as _, Sizable as _};
use ui::{Entity, SharedString};

use super::super::model::SettingsModel;
use super::super::{ids, states};
use super::PageInputs;

pub const PAGE: &str = "general";

pub const START_AT_LOGIN: &str = "general.start_at_login";
pub const MENU_BAR: &str = "general.menu_bar";
pub const KEEP_RUNNING: &str = "general.keep_running";
pub const CONFIRM_QUIT: &str = "general.confirm_quit";
/// The folder save dialogs open in; not set, the home folder.
pub const FILES_FOLDER: &str = "general.files_folder";

/// The defaults of the switches above.
pub const MENU_BAR_DEFAULT: bool = true;
pub const KEEP_RUNNING_DEFAULT: bool = true;
pub const CONFIRM_QUIT_DEFAULT: bool = false;

/// Every field General keeps.
pub const FIELDS: [&str; 5] = [
    START_AT_LOGIN,
    MENU_BAR,
    KEEP_RUNNING,
    CONFIRM_QUIT,
    FILES_FOLDER,
];

/// The control first on the page, for tests.
pub const FIRST: &str = "start-at-login";

/// The rows of the section `title`, or `None` when it is not General's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let model = &inputs.model;
    let items = match title {
        "Startup" => {
            let at_login = at_login(
                inputs,
                PAGE,
                "Start Isonomic at login",
                "Isonomic\u{2019}s services start when you sign in to this computer, with no window open.",
            );
            // Only where there is a menu bar icon to keep.
            let menu_bar = crate::menubar::SHOWN.then(|| {
                switch(
                    model,
                    "Show Isonomic in the menu bar",
                    "Keeps an icon in the menu bar while Isonomic runs. Takes effect the next time Isonomic opens.",
                    MENU_BAR,
                    MENU_BAR_DEFAULT,
                )
            });
            std::iter::once(at_login).chain(menu_bar).collect()
        }
        "Window" => vec![
            keep_running(model),
            switch(
                model,
                "Confirm before quitting",
                "Asks before Isonomic quits.",
                CONFIRM_QUIT,
                CONFIRM_QUIT_DEFAULT,
            ),
            // The window does not remember the app used last yet, so there
            // is nothing to choose.
            states::not_available(
                ids::control(PAGE, "open-on"),
                "Open on",
                "Opening on the last app used needs the window to remember it. This comes in an update.",
            ),
            states::later(
                ids::control(PAGE, "apps-kept-loaded"),
                "Apps kept loaded at once",
                "Comes in a later version.",
            ),
        ],
        "Language & region" => vec![
            language(),
            states::later(
                ids::control(PAGE, "time-format"),
                "Time format",
                "Comes in a later version.",
            ),
            states::later(
                ids::control(PAGE, "first-day-of-week"),
                "First day of the week",
                "Comes in a later version.",
            ),
        ],
        "Files" => vec![files_folder(inputs)],
        "Power" => vec![states::later(
            ids::control(PAGE, "keep-awake"),
            "Keep this computer awake while a task runs",
            "Comes in a later version.",
        )],
        _ => return None,
    };
    Some(items)
}

/// The folder the window's save dialogs open in, and Change.
fn files_folder(inputs: &PageInputs) -> SettingItem {
    let id = ids::control(PAGE, "files-folder");
    let (view, picking) = (inputs.view.clone(), inputs.files.picking);
    let retry = inputs.files.retry;
    let (action, label) = if retry {
        ("retry", "Retry")
    } else {
        ("change", "Change")
    };
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        states::findable(
            id.clone(),
            Button::new(ids::part(&id, action))
                .label(label)
                .small()
                .disabled(picking)
                .on_click(move |_, _, cx| {
                    let _ = view.update(cx, |view, cx| {
                        if retry {
                            view.retry_files_folder(cx);
                        } else {
                            view.choose_files_folder(cx);
                        }
                    });
                }),
        )
    });
    let folder = inputs.files.folder.as_deref().unwrap_or("Your home folder");
    let more = match &inputs.files.failed {
        Some(why) => why.as_str(),
        None if retry => "This change wasn\u{2019}t saved. The old folder is still in use.",
        None => "Used when no folder is chosen.",
    };
    let line = format!("{folder}. {more}");
    SettingItem::new("Where apps save files", field)
        .description(SharedString::from(line))
        .keywords([
            "Where apps save files",
            "Where files are saved",
            "Folder",
            "General",
        ])
}

/// Start at login, on the system's login item. Shown on General and on
/// Engine: one setting in two places. A copy that is not installed has no
/// login item, and says so.
pub fn at_login(
    inputs: &PageInputs,
    page: &'static str,
    title: &'static str,
    description: &'static str,
) -> SettingItem {
    let Some(login) = inputs.login.clone() else {
        return states::not_available(
            ids::control(page, FIRST),
            title,
            "This copy of Isonomic isn\u{2019}t installed, so it can\u{2019}t start at login.",
        )
        .keywords([title, "login", "General"]);
    };
    let view = inputs.view.clone();
    let on = login.on.unwrap_or(false);
    let field = SettingField::switch(
        move |_| on,
        move |on, cx| {
            let _ = view.update(cx, |view, cx| view.set_login(on, cx));
        },
    );
    let description = match &login.error {
        Some(why) => SharedString::from(format!("The system refused: {why}")),
        None => SharedString::from(description),
    };
    SettingItem::new(title, field)
        .description(description)
        .disabled(login.busy || login.on.is_none())
        .keywords([title, "login", "General"])
}

/// Keep running when the window is closed. Shown on General and on Engine.
pub fn keep_running(model: &Entity<SettingsModel>) -> SettingItem {
    switch(
        model,
        "Keep Isonomic running when the window is closed",
        "Apps and tasks carry on after the window closes.",
        KEEP_RUNNING,
        KEEP_RUNNING_DEFAULT,
    )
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
        .keywords([title, "General"])
}

/// One language in this version: shown, not changeable.
fn language() -> SettingItem {
    let field = SettingField::render(|_, _, _| {
        Button::new(ids::control(PAGE, "language"))
            .label("English")
            .accessibility_label("Language: English")
            .small()
            .disabled(true)
    });
    SettingItem::new("Language", field)
        .description("More languages come later.")
        .keywords(["Language"])
}
