// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Apps: the apps on the rail, each with a sub-page that says what it is
//! and leads to its permissions. The list is the window's own: the apps it
//! mounted, with what their manifests say. How much space an app uses and
//! when it was installed need the engine (G4, G14).

use ui::component::button::{Button, ButtonVariants as _};
use ui::component::description_list::DescriptionList;
use ui::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use ui::component::Sizable as _;
use ui::{IntoElement, SharedString};

use super::super::data_privacy::InstalledApp;
use super::super::{ids, states};
use super::{slug, PageInputs};

pub const PAGE: &str = "apps";

/// The sub-page of one app.
pub const APP_PAGE: &str = "apps/app";

/// Who makes the apps that come with Isonomic.
pub const FIRST_PARTY: &str = "Isonomic";

/// The id of an app's row: `settings.apps.com-isonomic-chat`.
pub fn row_id(app: &str) -> SharedString {
    ids::control(PAGE, &slug(app))
}

/// The id of a part of the app sub-page: `settings.apps.app.about`.
pub fn part_id(name: &str) -> SharedString {
    ids::part(&ids::control(PAGE, "app"), name)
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
            states::empty(id.clone(), "No apps", "No app is on the rail.", None)
        })
        .keywords(["Installed", "Apps"])];
    }
    inputs
        .apps
        .iter()
        .enumerate()
        .map(|(ix, app)| {
            let view = inputs.view.clone();
            let id = app.id.clone();
            let field = SettingField::render(move |_, _, _| {
                let (view, id) = (view.clone(), id.clone());
                let button = Button::new(row_id(&id))
                    .label("Details")
                    .small()
                    .ghost()
                    .on_click(move |_, _, cx| {
                        let id = id.clone();
                        let _ = view.update(cx, |view, cx| view.open_installed_app(id, cx));
                    });
                if ix == 0 {
                    states::findable(ids::section(PAGE, "Installed"), button).into_any_element()
                } else {
                    button.into_any_element()
                }
            });
            SettingItem::new(SharedString::from(app.name.clone()), field)
                .description(SharedString::from(format!("Version {}", app.version)))
                .keywords([app.name.as_str(), "Installed", "Apps"])
        })
        .collect()
}

/// The sub-page of the app whose details are open.
pub fn sub_page(inputs: &PageInputs) -> SettingPage {
    let open = inputs
        .app_open
        .as_deref()
        .and_then(|id| inputs.apps.iter().find(|app| app.id == id))
        .cloned();
    let title = open
        .as_ref()
        .map_or("App".to_string(), |app| app.name.clone());
    let page = SettingPage::new(title).key(APP_PAGE);
    let Some(app) = open else {
        let id = ids::control(PAGE, "app");
        return page.group(
            SettingGroup::new().item(SettingItem::render(move |_, _, _| {
                states::findable(id.clone(), states::loading(part_id("loading"), "App"))
            })),
        );
    };
    page.groups([
        SettingGroup::new().title("About").item(about(&app)),
        SettingGroup::new()
            .title("Settings and permissions")
            .items([
                // No app has settings of its own the window can open yet.
                states::not_available(
                    part_id("open-settings"),
                    "Open this app\u{2019}s settings",
                    "Apps can\u{2019}t show their own settings here yet.",
                ),
                permissions(&app, inputs),
            ]),
        SettingGroup::new()
            .title("Storage")
            .item(states::not_available(
                part_id("storage"),
                "Storage used by this app",
                "This needs an engine update.",
            )),
    ])
}

fn about(app: &InstalledApp) -> SettingItem {
    let (version, publisher) = (app.version.clone(), FIRST_PARTY);
    let field = SettingField::render(move |_, _, _| {
        states::findable(
            part_id("about"),
            DescriptionList::new()
                .columns(1)
                .item("Version", version.clone(), 1)
                .item("Publisher", publisher, 1),
        )
    });
    SettingItem::new("This app", field)
}

fn permissions(app: &InstalledApp, inputs: &PageInputs) -> SettingItem {
    let (view, id) = (inputs.view.clone(), app.id.clone());
    let field = SettingField::render(move |_, _, _| {
        let (view, id) = (view.clone(), id.clone());
        Button::new(part_id("permissions"))
            .label("Open")
            .small()
            .outline()
            .on_click(move |_, _, cx| {
                let id = id.clone();
                let _ = view.update(cx, |view, cx| view.open_app_permissions(id, cx));
            })
            .into_any_element()
    });
    SettingItem::new("Permissions", field)
        .description("Folders, web access and remembered approvals.")
}
