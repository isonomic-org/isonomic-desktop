// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! One app’s local settings and, where requested, its permission controls.
//!
//! Every permission change goes to the engine (`permissions.grant`,
//! `permissions.revoke`) and the app is read again after it. Unlinking and
//! revoking need no dialog: the app asks again next time.

use std::rc::Rc;
use ui::assets::IconName;

use isonomic_proto::agents::kits::Effect;
use isonomic_proto::permissions::{
    FolderAccess, KitState, LinkedFolder, Permissions, RememberedApproval,
};
use ui::base::{h_flex, v_flex};
use ui::component::alert::Alert;
use ui::component::button::Button;
use ui::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use ui::component::{ActiveTheme as _, Disableable as _, Sizable as _};
use ui::{div, IntoElement, ParentElement as _, SharedString, Styled as _};

use super::super::app_pages::InstalledApp;
use super::super::data::Loaded;
use super::super::data_privacy::{always, web, FILES_KIT, WEB_KIT};
use super::super::{icons, ids, states, APPS};
use super::{slug, PageInputs};

/// What `Settings::page` says of any app's page.
pub const PAGE: &str = "app";

const FOLDERS: &str = "Linked folders";
const WEB: &str = "Web access";
const APPROVALS: &str = "Remembered approvals";

/// The screen of the app `id`, as ids name it: `app.com-isonomic-chat`.
pub fn screen(id: &str) -> String {
    format!("{PAGE}.{}", slug(id))
}

/// The id of a part of the page of the app `id`:
/// `settings.app.com-isonomic-chat.folders`.
pub fn part_id(id: &str, name: &str) -> SharedString {
    ids::control(&screen(id), name)
}

/// The page of `app`.
pub fn build(app: &InstalledApp, inputs: &PageInputs, cx: &mut ui::App) -> SettingPage {
    let page = SettingPage::new(app.name.clone())
        .key(app.key())
        .icon(icons::icon(&app.icon))
        // What an app may reach has no default to go back to.
        .resettable(false);
    let page = match &app.own_page {
        Some(own) => own.draw(page, cx),
        None => page,
    };
    if !app.has_permissions() {
        return page;
    }
    let held = match inputs.privacy.held.get(&app.id) {
        Some(Loaded::Ready(held)) => held,
        held => {
            let failed = match held {
                Some(Loaded::Failed(why)) => Some(why.clone()),
                _ => None,
            };
            return page.group(SettingGroup::new().item(not_read(app, failed, inputs)));
        }
    };
    let mut groups = Vec::new();
    if let Some(why) = inputs.privacy.failed_of(&app.id) {
        let (id, why) = (part_id(&app.id, "failed"), why.to_string());
        groups.push(
            SettingGroup::new().item(SettingItem::render(move |_, _, _| {
                states::findable(id.clone(), Alert::error("failed", why.clone()))
            })),
        );
    }
    let only_you = format!("Only you can change this. {} can\u{2019}t.", app.name);
    let mut access = Vec::new();
    if app.names_kit(FILES_KIT) {
        access.push((FOLDERS, folders(app, held, inputs)));
    }
    if let Some(state) = web(held).filter(|_| app.names_kit(WEB_KIT)) {
        access.push((WEB, vec![web_access(app, state, inputs)]));
    }
    access.push((APPROVALS, vec![approvals(app, held, inputs)]));
    for (ix, (title, items)) in access.into_iter().enumerate() {
        let group = SettingGroup::new().title(title).items(items);
        groups.push(match ix {
            0 => group.description(only_you.clone()),
            _ => group,
        });
    }
    page.groups(groups)
}

/// The headings the page of `app` has once it is read.
fn titles(app: &InstalledApp) -> impl Iterator<Item = SharedString> {
    let folders = app.names_kit(FILES_KIT).then_some(FOLDERS);
    let web = app.names_kit(WEB_KIT).then_some(WEB);
    let all = folders.into_iter().chain(web).chain([APPROVALS]);
    all.map(SharedString::from)
}

/// The words the search finds a row of `app` by, besides its own.
fn words(app: &InstalledApp, title: &'static str) -> [SharedString; 3] {
    [app.name.clone().into(), title.into(), APPS.into()]
}

/// In place of the rows until the engine has said what `app` holds.
fn not_read(app: &InstalledApp, failed: Option<String>, inputs: &PageInputs) -> SettingItem {
    let offline = inputs.offline || inputs.engine.is_none();
    let (view, app_id) = (inputs.view.clone(), app.id.clone());
    SettingItem::render(move |_, _, _| {
        let error = part_id(&app_id, "error");
        match &failed {
            _ if offline => {
                states::findable(error, Alert::error("error", states::OFFLINE)).into_any_element()
            }
            Some(why) => {
                let (view, app) = (view.clone(), app_id.clone());
                let retry: states::Action = Rc::new(move |_, cx| {
                    let _ = view.update(cx, |view, cx| view.read_held(app.clone(), cx));
                });
                states::failed(error, why.clone(), retry).into_any_element()
            }
            None => states::loading(part_id(&app_id, "loading"), "Permissions").into_any_element(),
        }
    })
    // The search finds the page by what it will hold.
    .keywords(words(app, "Permissions").into_iter().chain(titles(app)))
}

fn usable(inputs: &PageInputs) -> bool {
    inputs.engine.is_some() && !inputs.offline
}

fn folders(app: &InstalledApp, held: &Permissions, inputs: &PageInputs) -> Vec<SettingItem> {
    let usable = usable(inputs);
    let busy = inputs.privacy.busy_of(&app.id);
    let picking = busy.contains("link");
    let (view, id) = (inputs.view.clone(), app.id.clone());
    let link = SettingField::render(move |_, _, _| {
        let (view, id) = (view.clone(), id.clone());
        Button::new(part_id(&id, "link-folder"))
            .label("Link a folder")
            .small()
            .loading(picking)
            .disabled(picking || !usable)
            .on_click(move |_, _, cx| {
                let id = id.clone();
                let _ = view.update(cx, |view, cx| view.choose_folder(id, cx));
            })
    });
    let link = SettingItem::new("Link a folder", link)
        .description("The app reads it without asking, and asks before each change.")
        .keywords(words(app, FOLDERS));
    if held.folders.is_empty() {
        let app_id = app.id.clone();
        let none = SettingItem::render(move |_, _, _| {
            states::empty(
                part_id(&app_id, "folders"),
                IconName::Folder,
                "No folders linked",
                "The app can\u{2019}t read any of your files.",
                None,
            )
            .into_any_element()
        });
        return vec![link, none.keywords(words(app, FOLDERS))];
    }
    let rows = held.folders.iter().enumerate().map(|(ix, folder)| {
        let unlink_id = part_id(&app.id, &format!("folders.{}.unlink", slug(&folder.id)));
        let (view, app_id, folder_id) = (inputs.view.clone(), app.id.clone(), folder.id.clone());
        let waiting = busy.contains(&folder.id);
        let field = SettingField::render(move |_, _, _| {
            let (view, app, id) = (view.clone(), app_id.clone(), folder_id.clone());
            let unlink = Button::new(unlink_id.clone())
                .label("Unlink")
                .small()
                .loading(waiting)
                .disabled(waiting || !usable)
                .on_click(move |_, _, cx| {
                    let (app, id) = (app.clone(), id.clone());
                    let _ = view.update(cx, |view, cx| view.unlink_folder(app, id, cx));
                });
            // The first row carries the list's id, so the search lands on it.
            if ix == 0 {
                states::findable(part_id(&app_id, "folders"), unlink).into_any_element()
            } else {
                unlink.into_any_element()
            }
        });
        SettingItem::new(folder.name.clone(), field)
            .description(folder_line(folder))
            .keywords(words(app, FOLDERS))
    });
    std::iter::once(link).chain(rows).collect()
}

/// A folder's path, access and whether it can be reached now.
pub fn folder_line(folder: &LinkedFolder) -> String {
    let access = match folder.access {
        FolderAccess::Read => "Read only",
        FolderAccess::ReadWrite => "Read, and change after asking",
        _ => "Access from a newer engine",
    };
    let reach = if folder.reachable {
        " · Reachable"
    } else {
        " \u{b7} Can\u{2019}t be reached now"
    };
    format!("{} \u{b7} {access}{reach}", folder.path)
}

fn web_access(app: &InstalledApp, state: KitState, inputs: &PageInputs) -> SettingItem {
    let on = state == KitState::On;
    let waiting = inputs.privacy.busy_of(&app.id).contains(WEB_KIT);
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
        .keywords(words(app, WEB))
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
    let list: Vec<_> = always(held)
        .into_iter()
        .map(|approval| (approval.id.clone(), effect_words(approval)))
        .collect();
    let mut keywords = words(app, APPROVALS).to_vec();
    keywords.extend(
        list.iter()
            .map(|(_, effect)| SharedString::from(effect.clone())),
    );
    // Clear all is revoking them already.
    let usable = usable(inputs) && !inputs.privacy.clearing;
    let busy = inputs.privacy.busy_of(&app.id);
    let (view, app_id) = (inputs.view.clone(), app.id.clone());
    SettingItem::render(move |_, _, cx| {
        if list.is_empty() {
            return states::empty(
                part_id(&app_id, "approvals"),
                IconName::CheckmarkOutline,
                "Nothing remembered",
                "The app asks each time it needs your yes.",
                None,
            )
            .into_any_element();
        }
        // The engine supplies an effect and scope, but no grant timestamp.
        let header = h_flex()
            .w_full()
            .gap_2()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(div().flex_1().min_w_0().child("Action"))
            .child(div().w_20().child("Approval"))
            .child(div().w_20());
        let mut rows = v_flex().w_full().child(header);
        for (id, effect) in &list {
            let revoke_id = part_id(&app_id, &format!("approvals.{}.revoke", slug(id)));
            let (view, app_id, id) = (view.clone(), app_id.clone(), id.clone());
            let waiting = busy.contains(&id);
            rows = rows.child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .py_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(div().flex_1().min_w_0().child(effect.clone()))
                    .child(div().w_20().child("Always"))
                    .child(
                        div().w_20().child(
                            Button::new(revoke_id)
                                .label("Revoke")
                                .small()
                                .loading(waiting)
                                .disabled(waiting || !usable)
                                .on_click(move |_, _, cx| {
                                    let (app, id) = (app_id.clone(), id.clone());
                                    let _ = view
                                        .update(cx, |view, cx| view.revoke_approval(app, id, cx));
                                }),
                        ),
                    ),
            );
        }
        states::findable(part_id(&app_id, "approvals"), rows).into_any_element()
    })
    .keywords(keywords)
}
