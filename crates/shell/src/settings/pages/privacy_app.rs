// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! One app's permissions: the folders linked to it, its web access, the
//! approvals it remembers, and what its manifest asked for. Every change
//! goes to the engine (`permissions.grant`, `permissions.revoke`) and the
//! app is read again after it. Unlinking and revoking need no dialog: the
//! app asks again next time.

use isonomic_proto::agents::kits::Effect;
use isonomic_proto::permissions::{
    FolderAccess, KitState, LinkedFolder, Permissions, RememberedApproval,
};
use ui::base::{h_flex, v_flex};
use ui::component::alert::Alert;
use ui::component::button::Button;
use ui::component::description_list::DescriptionList;
use ui::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use ui::component::{Disableable as _, Sizable as _};
use ui::{div, IntoElement, ParentElement as _, SharedString, Styled as _};

use super::super::data::Loaded;
use super::super::data_privacy::{always, web, InstalledApp, WEB_KIT};
use super::super::privacy_ops::APP_PAGE;
use super::super::{ids, states};
use super::privacy::PAGE;
use super::{slug, PageInputs};

/// The id of a part of the sub-page: `settings.privacy.app.folders`.
pub fn part_id(name: &str) -> SharedString {
    ids::part(&ids::control(PAGE, "app"), name)
}

/// The sub-page of the app whose permissions are open.
pub fn sub_page(inputs: &PageInputs) -> SettingPage {
    let open = inputs
        .privacy
        .open
        .as_deref()
        .and_then(|id| inputs.apps.iter().find(|app| app.id == id))
        .cloned();
    let title = open
        .as_ref()
        .map_or("App".to_string(), |app| app.name.clone());
    let page = SettingPage::new(title).key(APP_PAGE);
    let held = open
        .as_ref()
        .and_then(|app| inputs.privacy.held.get(&app.id))
        .cloned()
        .unwrap_or_default();
    let (Some(app), Loaded::Ready(held)) = (open, held.clone()) else {
        let id = ids::control(PAGE, "app");
        let offline = inputs.offline || inputs.engine.is_none();
        let failed = match held {
            Loaded::Failed(why) => Some(why),
            _ => None,
        };
        let (view, open_id) = (inputs.view.clone(), inputs.privacy.open.clone());
        return page.group(
            SettingGroup::new().item(SettingItem::render(move |_, _, _| {
                let shown = match (&failed, offline) {
                    (_, true) => {
                        states::findable(part_id("error"), Alert::error("error", states::OFFLINE))
                            .into_any_element()
                    }
                    (Some(why), false) => {
                        let (view, app) = (view.clone(), open_id.clone());
                        let retry: states::Action = std::rc::Rc::new(move |_, cx| {
                            if let Some(app) = app.clone() {
                                let _ = view.update(cx, |view, cx| view.read_held(app, cx));
                            }
                        });
                        states::failed(part_id("error"), why.clone(), retry).into_any_element()
                    }
                    (None, false) => {
                        states::loading(part_id("loading"), "Permissions").into_any_element()
                    }
                };
                states::findable(id.clone(), shown)
            })),
        );
    };
    let mut groups = Vec::new();
    if let Some(why) = inputs.privacy.failed.clone() {
        groups.push(
            SettingGroup::new().item(SettingItem::render(move |_, _, _| {
                states::findable(part_id("failed"), Alert::error("failed", why.clone()))
            })),
        );
    }
    groups.push(
        SettingGroup::new()
            .title("Linked folders")
            .items(folders(&app, &held, inputs)),
    );
    groups.push(
        SettingGroup::new()
            .title("Web access")
            .item(web_access(&app, &held, inputs)),
    );
    groups.push(
        SettingGroup::new()
            .title("Remembered approvals")
            .item(approvals(&app, &held, inputs)),
    );
    groups.push(
        SettingGroup::new()
            .title("What this app asked for")
            .item(manifest(&app))
            .item(states::later(
                part_id("other-tool-kits"),
                "Other tool kits",
                "Comes in a later version.",
            )),
    );
    page.groups(groups)
}

fn usable(inputs: &PageInputs) -> bool {
    inputs.engine.is_some() && !inputs.offline
}

fn folders(app: &InstalledApp, held: &Permissions, inputs: &PageInputs) -> Vec<SettingItem> {
    let usable = usable(inputs);
    let picking = inputs.privacy.busy.contains("link");
    let names_files = app.names_kit(isonomic_proto::permissions::FILES_KIT);
    let (view, id) = (inputs.view.clone(), app.id.clone());
    let link = SettingField::render(move |_, _, _| {
        let (view, id) = (view.clone(), id.clone());
        Button::new(part_id("link-folder"))
            .label("Link a folder")
            .small()
            .outline()
            .loading(picking)
            .disabled(picking || !usable || !names_files)
            .on_click(move |_, _, cx| {
                let id = id.clone();
                let _ = view.update(cx, |view, cx| view.choose_folder(id, cx));
            })
    });
    let link = SettingItem::new("Link a folder", link).description(if names_files {
        "The app reads it without asking, and asks before each change."
    } else {
        "This app doesn\u{2019}t work with folders."
    });
    let list: Vec<LinkedFolder> = held.folders.clone();
    let busy = inputs.privacy.busy.clone();
    let (view, app_id) = (inputs.view.clone(), app.id.clone());
    let shown = SettingItem::render(move |_, _, _| {
        if list.is_empty() {
            return states::empty(
                part_id("folders"),
                "No folders linked",
                "The app can\u{2019}t read any of your files.",
                None,
            )
            .into_any_element();
        }
        let mut rows = v_flex().w_full().gap_2();
        for folder in &list {
            let unlink_id = ids::part(&part_id(&format!("folders.{}", slug(&folder.id))), "unlink");
            let (view, app_id, folder_id) = (view.clone(), app_id.clone(), folder.id.clone());
            let waiting = busy.contains(&folder.id);
            let unlink = Button::new(unlink_id)
                .label("Unlink")
                .small()
                .outline()
                .loading(waiting)
                .disabled(waiting || !usable)
                .on_click(move |_, _, cx| {
                    let (app, id) = (app_id.clone(), folder_id.clone());
                    let _ = view.update(cx, |view, cx| view.unlink_folder(app, id, cx));
                });
            rows = rows.child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .justify_between()
                    .child(
                        v_flex()
                            .child(div().child(folder.name.clone()))
                            .child(div().text_sm().child(folder_line(folder))),
                    )
                    .child(unlink),
            );
        }
        states::findable(part_id("folders"), rows).into_any_element()
    });
    vec![
        link,
        shown.keywords(["Linked folders", "Privacy & permissions"]),
    ]
}

/// A folder's path, access and whether it can be reached now.
pub fn folder_line(folder: &LinkedFolder) -> String {
    let access = match folder.access {
        FolderAccess::Read => "Read only",
        FolderAccess::ReadWrite => "Read, and change after asking",
        _ => "Access from a newer engine",
    };
    let reach = if folder.reachable {
        ""
    } else {
        " \u{b7} Can\u{2019}t be reached now"
    };
    format!("{} \u{b7} {access}{reach}", folder.path)
}

fn web_access(app: &InstalledApp, held: &Permissions, inputs: &PageInputs) -> SettingItem {
    let Some(state) = web(held) else {
        return SettingItem::render(|_, _, _| {
            states::findable(
                part_id("web"),
                div().child("This app doesn\u{2019}t use the web."),
            )
        });
    };
    let on = state == KitState::On;
    let waiting = inputs.privacy.busy.contains(WEB_KIT);
    let (view, id) = (inputs.view.clone(), app.id.clone());
    let field = SettingField::switch(
        move |_| on,
        move |on, cx| {
            let id = id.clone();
            let _ = view.update(cx, |view, cx| view.set_web(id, on, cx));
        },
    );
    let description = match state {
        KitState::NotAsked => "Not asked yet. The app asks the first time it needs the web.",
        KitState::On => "The app may read web pages and search.",
        _ => "The app can\u{2019}t reach the web.",
    };
    SettingItem::new("Web access", field)
        .description(description)
        .disabled(waiting || !usable(inputs))
}

/// An approval's effect, in words.
pub fn effect_words(approval: &RememberedApproval) -> String {
    let effect = match &approval.effect {
        Some(Effect::ReadsPrivateData) => "Read your files",
        Some(Effect::ModifiesData) => "Change your files",
        Some(Effect::IngestsUntrustedContent) => "Bring in web content",
        Some(Effect::ActsOutward) => "Act outside this computer",
        Some(Effect::ExecutesCode) => "Run code",
        _ => "Allowed",
    };
    match &approval.scope {
        Some(scope) => format!("{effect}: {}", scope.label),
        None => effect.to_string(),
    }
}

fn approvals(app: &InstalledApp, held: &Permissions, inputs: &PageInputs) -> SettingItem {
    let list: Vec<RememberedApproval> = always(held).into_iter().cloned().collect();
    // Clear all is revoking them already.
    let usable = usable(inputs) && !inputs.privacy.clearing;
    let busy = inputs.privacy.busy.clone();
    let (view, app_id) = (inputs.view.clone(), app.id.clone());
    SettingItem::render(move |_, _, _| {
        if list.is_empty() {
            return states::empty(
                part_id("approvals"),
                "Nothing remembered",
                "The app asks each time it needs your yes.",
                None,
            )
            .into_any_element();
        }
        let mut rows = v_flex().w_full().gap_2();
        for approval in &list {
            let revoke_id = ids::part(
                &part_id(&format!("approvals.{}", slug(&approval.id))),
                "revoke",
            );
            let (view, app_id, id) = (view.clone(), app_id.clone(), approval.id.clone());
            let waiting = busy.contains(&approval.id);
            rows = rows.child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .justify_between()
                    .child(div().child(effect_words(approval)))
                    .child(
                        Button::new(revoke_id)
                            .label("Revoke")
                            .small()
                            .outline()
                            .loading(waiting)
                            .disabled(waiting || !usable)
                            .on_click(move |_, _, cx| {
                                let (app, id) = (app_id.clone(), id.clone());
                                let _ =
                                    view.update(cx, |view, cx| view.revoke_approval(app, id, cx));
                            }),
                    ),
            );
        }
        states::findable(part_id("approvals"), rows).into_any_element()
    })
    .keywords(["Remembered approvals", "Privacy & permissions"])
}

/// A tool kit, in words.
pub fn kit_words(kit: &str) -> &str {
    match kit {
        "files" => "Files in linked folders",
        WEB_KIT => "Web pages and search",
        "skills" => "Your skills",
        other => other,
    }
}

fn manifest(app: &InstalledApp) -> SettingItem {
    let kits: Vec<String> = app.kits.iter().map(|k| kit_words(k).to_string()).collect();
    SettingItem::render(move |_, _, _| {
        let shown = if kits.is_empty() {
            div()
                .child("Nothing beyond its own data.")
                .into_any_element()
        } else {
            let mut list = DescriptionList::new().columns(1);
            for kit in &kits {
                list = list.item("Tool kit", kit.clone(), 1);
            }
            list.into_any_element()
        };
        states::findable(part_id("manifest"), shown)
    })
}
