// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Notifications: what the window may tell the person about, per app, and
//! how. Every switch is the window's own; `notices` obeys them. What no
//! notice is sent for yet, and the sound and the badge, are saved and said
//! on the page. Whether the system lets the window notify is not read, so
//! its banner is not drawn.

use serde_json::Value;
use ui::assets::IconName;
use ui::component::setting::{SettingField, SettingItem};
use ui::SharedString;

use super::super::{ids, states};
use super::general::switch;
use super::PageInputs;

pub const PAGE: &str = "notifications";

pub const APPROVALS: &str = "notify.approvals";
pub const DOWNLOADS: &str = "notify.downloads";
pub const ENGINE: &str = "notify.engine";
pub const UPDATES: &str = "notify.updates";
pub const BACKUPS: &str = "notify.backups";
pub const ACCOUNT: &str = "notify.account";
pub const SOUND: &str = "notify.sound";
pub const BADGE: &str = "notify.badge";
pub const SHOW_CONTENT: &str = "notify.show_content";

/// The field of the app `id`'s switch: `notify.app.com.isonomic.chat`.
pub fn app_field(id: &str) -> String {
    format!("notify.app.{id}")
}

/// Said at the top of the page while some of its switches wait.
pub const NOT_SENT_YET: &str = "Isonomic notifies you while you are in another app. Approvals, \
backups, a computer leaving, sign-in changes, the sound and the badge come later. Your choices \
are saved.";

/// The control first on the page, for tests.
pub const FIRST: &str = "not-sent-yet";

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let model = &inputs.model;
    let on = |title, description, field| {
        switch(model, title, description, field, true).keywords([title, "Notifications"])
    };
    let items = match title {
        "System" => vec![SettingItem::render(|_, _, _| {
            states::findable(
                ids::control(PAGE, FIRST),
                states::note("note", NOT_SENT_YET),
            )
        })
        .keywords(["Notifications", "System"])],
        "What to notify" => vec![
            on(
                "Approvals waiting",
                "When an app needs your yes before it goes on.",
                APPROVALS,
            ),
            on(
                "Downloads finished or failed",
                "Models you download in Settings.",
                DOWNLOADS,
            ),
            on(
                "Engine problems",
                "When a service stops or can\u{2019}t start.",
                ENGINE,
            ),
            on(
                "Updates ready",
                "When an update is ready to install.",
                UPDATES,
            ),
            on(
                "Backups failed",
                "When a backup could not be made.",
                BACKUPS,
            ),
            // A computer joining is told (`notices`); one leaving and
            // sign-in changes wait until the engine reports them (G13).
            on(
                "Account changes",
                "A computer joined or left, or a sign-in method changed.",
                ACCOUNT,
            ),
            states::later(
                ids::control(PAGE, "automation-results"),
                "Automation results and failures",
                "Comes in a later version.",
            ),
            states::later(
                ids::control(PAGE, "device-paired"),
                "A device was paired or its roles changed",
                "Comes in a later version.",
            ),
        ],
        "Per app" => per_app(inputs),
        "Style" => vec![
            on(
                "Play a sound",
                "A short sound with each notification.",
                SOUND,
            ),
            on(
                "Show a badge on the icon",
                "A count on the app\u{2019}s icon.",
                BADGE,
            ),
            switch(
                model,
                "Show content in notifications",
                "When off, a notification says only which app it is from.",
                SHOW_CONTENT,
                false,
            )
            .keywords(["Show content in notifications", "Notifications"]),
        ],
        _ => return None,
    };
    Some(items)
}

/// One switch per app in the window, kept under the app's id.
fn per_app(inputs: &PageInputs) -> Vec<SettingItem> {
    if inputs.apps.is_empty() {
        let id = ids::section(PAGE, "Per app");
        return vec![SettingItem::render(move |_, _, _| {
            states::empty(
                id.clone(),
                IconName::Notification,
                "No apps",
                "Apps you add can notify you.",
                None,
            )
        })
        .keywords(["Per app", "Notifications"])];
    }
    inputs
        .apps
        .iter()
        .map(|app| {
            let field = app_field(&app.id);
            let (read, write) = (inputs.model.clone(), inputs.model.clone());
            let kept = field.clone();
            let switch = SettingField::switch(
                move |cx| read.read(cx).flag(&field, true),
                move |on, cx| {
                    write.update(cx, |model, cx| model.set(&kept, Value::Bool(on), cx));
                },
            )
            .default_value(true);
            SettingItem::new(SharedString::from(app.name.clone()), switch)
                .description("Allow this app to notify you.")
                .keywords([app.name.as_str(), "Per app", "Notifications"])
        })
        .collect()
}
