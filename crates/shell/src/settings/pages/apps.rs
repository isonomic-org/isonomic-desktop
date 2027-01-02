// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Installed apps: the apps in the window, each with a button to its own
//! page where it has one. The list is the window's own: the apps it
//! mounted, with what their manifests say. How much space an app uses and
//! when it was installed need the engine (G4, G14).

use ui::assets::IconName;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::setting::{SettingField, SettingItem};
use ui::component::Sizable as _;
use ui::{div, IntoElement, ParentElement as _, SharedString};

use super::super::{ids, states};
use super::{slug, PageInputs};

pub const PAGE: &str = "apps";

/// The id of an app's row: `settings.apps.com-isonomic-chat`.
pub fn row_id(app: &str) -> SharedString {
    ids::control(PAGE, &slug(app))
}

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let later = |name: &str, title: &'static str| {
        states::later(ids::control(PAGE, name), title, "Comes in a later version.")
    };
    let items = match title {
        "Installed" => installed(inputs),
        "Updates" => vec![
            later("update-automatically", "Update apps automatically"),
            later("updates-available", "Updates available"),
        ],
        "Open files with" => vec![later("open-files-with", "Open files with")],
        "Store" => vec![
            later("app-catalog", "Open the App catalog"),
            later("remove-app", "Remove an app"),
        ],
        _ => return None,
    };
    Some(items)
}

fn installed(inputs: &PageInputs) -> Vec<SettingItem> {
    if inputs.apps.is_empty() {
        let id = ids::section(PAGE, "Installed");
        return vec![SettingItem::render(move |_, _, _| {
            states::empty(
                id.clone(),
                IconName::Apps,
                "No apps",
                "No app is installed.",
                None,
            )
        })
        .keywords(["Installed apps"])];
    }
    inputs
        .apps
        .iter()
        .enumerate()
        .map(|(ix, app)| {
            let (view, id, paged) = (inputs.view.clone(), app.id.clone(), app.has_page());
            let field = SettingField::render(move |_, _, _| {
                let open = paged.then(|| {
                    let (view, id) = (view.clone(), id.clone());
                    Button::new(row_id(&id))
                        .label("Open")
                        .small()
                        .ghost()
                        .on_click(move |_, _, cx| {
                            let _ = view.update(cx, |view, cx| view.open_app_page(&id, cx));
                        })
                });
                let row = div().children(open);
                if ix == 0 {
                    states::findable(ids::section(PAGE, "Installed"), row).into_any_element()
                } else {
                    row.into_any_element()
                }
            });
            SettingItem::new(SharedString::from(app.name.clone()), field)
                .description(SharedString::from(format!("Version {}", app.version)))
                .keywords([app.name.as_str(), "Installed apps"])
        })
        .collect()
}
