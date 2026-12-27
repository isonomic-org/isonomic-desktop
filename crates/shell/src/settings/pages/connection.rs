// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! One connection's sub-page: its state and last error, its tools (read
//! only: the engine has no per-tool switch yet, G11), and Remove. Sign
//! out, recent calls and the server's log come later.

use std::rc::Rc;
use ui::assets::IconName;

use ui::component::button::Button;
use ui::component::description_list::DescriptionList;
use ui::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use ui::component::{Disableable as _, Sizable as _};
use ui::{div, IntoElement, ParentElement as _, SharedString, Styled as _};

use super::super::connectors_ops::CONNECTION_PAGE;
use super::super::data::Loaded;
use super::super::dialogs::confirm;
use super::super::{ids, states};
use super::connectors::{state_word, PAGE};
use super::PageInputs;

/// Said in place of a switch per tool, until the engine has one.
pub const TOOLS_NOTE: &str = "A tool that reads runs without asking. A tool that acts asks first.";

/// The id of a part of the sub-page: `settings.connectors.connection.status`.
pub fn part_id(name: &str) -> SharedString {
    ids::part(&ids::control(PAGE, "connection"), name)
}

/// The connection sub-page, under Connectors.
pub fn sub_page(inputs: &PageInputs) -> SettingPage {
    let open = inputs
        .connectors
        .open
        .as_deref()
        .and_then(|id| inputs.connectors.connection(id))
        .cloned();
    let title = open
        .as_ref()
        .map_or_else(|| "Connection".to_string(), |c| c.name.clone());
    let page = SettingPage::new(title).key(CONNECTION_PAGE);
    let Some(connection) = open else {
        let id = ids::control(PAGE, "connection");
        return page.group(
            SettingGroup::new().item(SettingItem::render(move |_, _, _| {
                states::findable(
                    id.clone(),
                    states::loading(part_id("loading"), "Connection"),
                )
            })),
        );
    };
    let (word, tone) = state_word(connection.state);
    let error = connection.error.clone();
    let status = SettingField::render(move |_, _, cx| {
        states::findable(part_id("status"), states::badge("state", word, tone, cx))
    });
    let status = SettingItem::new("Status", status).description(SharedString::from(
        error.unwrap_or_else(|| "No errors.".to_string()),
    ));
    let mut groups = vec![
        SettingGroup::new().title("Status").item(status),
        SettingGroup::new().title("Tools").items(tools(inputs)),
        SettingGroup::new()
            .title("Remove")
            .item(remove(&connection.id, &connection.name, inputs)),
    ];
    // Rows for a later version are left out, as on every other page.
    let later = inputs.left_out.then(|| {
        SettingGroup::new().title("Later").items([
            states::later(part_id("sign-out"), "Sign out", "Comes in a later version."),
            states::later(
                part_id("recent-calls"),
                "Recent calls",
                "Comes in a later version.",
            ),
            states::later(
                part_id("server-log"),
                "Server log",
                "Comes in a later version.",
            ),
        ])
    });
    groups.extend(later);
    page.groups(groups)
}

fn tools(inputs: &PageInputs) -> Vec<SettingItem> {
    let id = part_id("tools");
    let body = match &inputs.connectors.tools {
        Loaded::Waiting => None,
        Loaded::Failed(why) => Some(Err(why.clone())),
        Loaded::Ready(tools) => Some(Ok(tools.clone())),
    };
    vec![SettingItem::render(move |_, _, _| {
        let shown = match &body {
            None => states::loading(ids::part(&id, "loading"), "Tools").into_any_element(),
            Some(Err(why)) => states::findable(
                ids::part(&id, "error"),
                ui::component::alert::Alert::error("error", why.clone()),
            )
            .into_any_element(),
            Some(Ok(tools)) if tools.is_empty() => states::empty(
                ids::part(&id, "empty"),
                IconName::Tools,
                "No tools",
                "This server offers no tools.",
                None,
            )
            .into_any_element(),
            Some(Ok(tools)) => {
                let mut list = DescriptionList::new().columns(1);
                for tool in tools {
                    list = list.item(tool.name.clone(), tool.description.clone(), 1);
                }
                list.into_any_element()
            }
        };
        states::findable(
            id.clone(),
            ui::base::v_flex()
                .w_full()
                .gap_2()
                .child(div().child(TOOLS_NOTE))
                .child(shown),
        )
    })]
}

/// Ask before removing the connection `id`, called `name`, and remove it
/// once confirmed.
pub fn ask_remove(
    view: ui::WeakEntity<super::super::Settings>,
    id: String,
    name: String,
    window: &mut ui::Window,
    cx: &mut ui::App,
) {
    confirm::open(
        ids::control(PAGE, "remove-dialog"),
        format!("Remove {name}?"),
        "Apps can no longer use its tools, and its sign-in is forgotten.",
        "Remove",
        Rc::new(move |_, cx| {
            let id = id.clone();
            let _ = view.update(cx, |view, cx| view.remove_connection(id, cx));
        }),
        window,
        cx,
    );
}

fn remove(id: &str, name: &str, inputs: &PageInputs) -> SettingItem {
    let busy = inputs.connectors.removing.contains(id);
    let usable = inputs.engine.is_some() && !inputs.offline;
    let (view, id, name) = (inputs.view.clone(), id.to_string(), name.to_string());
    let field = SettingField::render(move |_, _, _| {
        let (view, id, name) = (view.clone(), id.clone(), name.clone());
        Button::new(part_id("remove"))
            .label("Remove")
            .small()
            .loading(busy)
            .disabled(busy || !usable)
            .on_click(move |_, window, cx| {
                ask_remove(view.clone(), id.clone(), name.clone(), window, cx)
            })
    });
    let failed = inputs.connectors.failed.clone().map(|(_, why)| why);
    SettingItem::new("Remove this connection", field).description(SharedString::from(
        failed.unwrap_or_else(|| "Apps stop using it at once.".to_string()),
    ))
}
