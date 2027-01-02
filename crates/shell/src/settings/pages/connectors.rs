// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Connectors: what is connected, live from the engine's `connection`
//! events; the catalogue of services to connect (the window's own copy,
//! since the engine has none yet, G11); and servers added by hand. Each
//! connection opens its own sub-page (`connection`). Through
//! `connections.list`, `add`, `sign_in`, `remove` and `tools`.

use isonomic_proto::connections::{Connection, ConnectionState};
use ui::assets::IconName;
use ui::component::button::Button;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::{Disableable as _, Sizable as _};
use ui::extra::common::Tone;
use ui::{div, IntoElement, ParentElement as _, SharedString, Styled as _};

use super::super::dialogs::add_connection::{self, Kind};
use super::super::listing::{self, Choice, Tile};
use super::super::{icons, ids, nav, states};
use super::connection;
use super::models::{not_listed, Retry};
use super::{slug, PageInputs};
use crate::connectors::{self as catalogue, Access, Connector, Endpoint, CONNECTORS};
use crate::logos;

pub const PAGE: &str = "connectors";
pub const FIRST: &str = "connected";

/// The window setting that offers developer tools, local servers among
/// them (Advanced, "Show developer tabs").
pub const DEVELOPER_TABS: &str = "advanced.developer_tabs";

/// Why a catalogue entry cannot be connected yet.
pub const COMING_SOON: &str = "Isonomic is registering with this service.";

const LOAD: Retry = |view, cx| view.load_connections(cx);

/// The id of a connection's row on Connected, or of a part of it.
pub fn row_id(connection: &str, part: &str) -> SharedString {
    let row = ids::control(PAGE, &format!("connected.{}", slug(connection)));
    if part.is_empty() {
        row
    } else {
        ids::part(&row, part)
    }
}

/// The id of a catalogue entry's row.
pub fn entry_id(key: &str) -> SharedString {
    ids::control(PAGE, &format!("catalog.{}", slug(key)))
}

/// A connection's state in a word, and how it reads at a glance.
pub fn state_word(state: ConnectionState) -> (&'static str, Tone) {
    match state {
        ConnectionState::Ready => ("Connected", Tone::Success),
        ConnectionState::Connecting => ("Connecting", Tone::Info),
        ConnectionState::NeedsSignIn => ("Needs sign-in", Tone::Warning),
        ConnectionState::Failed => ("Failed", Tone::Danger),
        _ => ("Unknown", Tone::Neutral),
    }
}

/// Said under the page's title.
pub const LINE: &str = "The outside tools your apps can use when you ask them to.";

/// The rows of the section `title`, or `None` when it is not Connectors'.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Connected" => connected(inputs),
        "Catalog" => catalog(inputs),
        "Custom" => custom(inputs),
        _ => return None,
    };
    Some(items)
}

fn select_tab(inputs: &PageInputs, tab: usize) -> states::Action {
    let selection = inputs.selection.clone();
    std::rc::Rc::new(move |_, cx| {
        let page = nav::index(PAGE).unwrap_or_default();
        selection.update(cx, |selection, cx| selection.select_tab(page, tab, cx));
    })
}

fn connected(inputs: &PageInputs) -> Vec<SettingItem> {
    let id = ids::section(PAGE, "Connected");
    if let Some(item) = not_listed(
        id.clone(),
        ("Connectors", "Connected"),
        &inputs.connectors.list,
        inputs,
        LOAD,
    ) {
        return vec![item];
    }
    let list = inputs.connectors.list.ready().cloned().unwrap_or_default();
    if list.is_empty() {
        let browse = select_tab(inputs, 1);
        return vec![SettingItem::render(move |_, _, _| {
            let browse = browse.clone();
            states::findable(
                id.clone(),
                ui::base::v_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(states::empty(
                        ids::part(&id, "empty"),
                        IconName::Plug,
                        "Nothing connected yet",
                        "Connect a tool and your apps can use it when you ask.",
                        None,
                    ))
                    .child(
                        Button::new(ids::control(PAGE, "connected.browse"))
                            .label("See the catalog")
                            .small()
                            .on_click(move |_, window, cx| browse(window, cx)),
                    ),
            )
        })
        .keywords(["Connected", "Connectors"])];
    }
    list.iter()
        .enumerate()
        .map(|(ix, connection)| connected_row(ix == 0, connection, inputs))
        .chain([safety_note()])
        .collect()
}

/// Said under the list of connections.
pub const SAFETY: &str =
    "Apps use a connector only when you ask them to, and you can remove it at any time.";

/// The grey note under the list, with the design's shield.
fn safety_note() -> SettingItem {
    SettingItem::render(|_, _, _| {
        states::findable(
            ids::control(PAGE, "connected.note"),
            states::note("note", SAFETY).icon(icons::icon("security")),
        )
    })
}

/// The logo of the catalogue entry `key`, from the logos onboarding shows.
fn logo(key: Option<&str>) -> Tile {
    let entry = key.and_then(|key| CONNECTORS.iter().find(|c| c.key == key));
    Tile::logo(entry.and_then(|c| c.logo).and_then(logos::named))
}

fn connected_row(first: bool, connection: &Connection, inputs: &PageInputs) -> SettingItem {
    let id = connection.id.clone();
    let name: SharedString = connection.name.clone().into();
    let (word, tone) = state_word(connection.state);
    let needs = connection.state == ConnectionState::NeedsSignIn;
    let signing = inputs.connectors.signing_in.contains(&id);
    let usable = !inputs.offline;
    let removable = inputs.engine.is_some() && usable;
    let view = inputs.view.clone();
    let end_name = name.clone();
    let end = move |window: &mut ui::Window, cx: &mut ui::App| {
        let sign_in = needs.then(|| {
            let (view, id) = (view.clone(), id.clone());
            Button::new(row_id(&id, "sign-in"))
                .label("Sign in again")
                .small()
                .loading(signing)
                .disabled(signing || !usable)
                .on_click(move |_, _, cx| {
                    let id = id.clone();
                    let _ = view.update(cx, |view, cx| view.sign_in(id, cx));
                })
        });
        let open: states::Action = {
            let (view, id) = (view.clone(), id.clone());
            std::rc::Rc::new(move |_, cx| {
                let id = id.clone();
                let _ = view.update(cx, |view, cx| view.open_connection(id, cx));
            })
        };
        let mut choices = vec![Choice::new("Details", open.clone())];
        if removable {
            let (view, id, name) = (view.clone(), id.clone(), end_name.clone());
            let remove: states::Action = std::rc::Rc::new(move |window, cx| {
                connection::ask_remove(view.clone(), id.clone(), name.to_string(), window, cx)
            });
            choices.push(Choice::new("Remove\u{2026}", remove).destructive());
        }
        let parts = [
            Some(states::badge("state", word, tone, cx).into_any_element()),
            sign_in.map(IntoElement::into_any_element),
            Some(listing::more(
                row_id(&id, "more"),
                format!("More for {end_name}"),
                choices,
                window,
                cx,
            )),
            Some(
                listing::opens(row_id(&id, ""), format!("Open {end_name}"), open)
                    .into_any_element(),
            ),
        ];
        states::row_end(
            None,
            first.then(|| ids::section(PAGE, "Connected")),
            parts.into_iter().flatten(),
        )
    };
    let failed = inputs
        .connectors
        .failed
        .as_ref()
        .filter(|(failed, _)| *failed == connection.id)
        .map(|(_, why)| why.clone());
    let tools = match connection.tools {
        1 => "1 tool".to_string(),
        n => format!("{n} tools"),
    };
    let description = failed.or_else(|| connection.error.clone()).unwrap_or(tools);
    listing::item(
        name,
        description,
        logo(connection.key.as_deref()),
        ["Connected".into(), "Connectors".into()],
        end,
    )
}

fn catalog(inputs: &PageInputs) -> Vec<SettingItem> {
    let mut items = vec![catalog_search(inputs), catalog_filter(inputs)];
    let sought = inputs.connectors.search.clone();
    let category = inputs.connectors.category.clone();
    let tab = catalogue::tabs()
        .iter()
        .position(|tab| *tab == category)
        .unwrap_or(0);
    let shown: Vec<&'static Connector> = CONNECTORS
        .iter()
        .filter(|c| c.endpoint != Endpoint::Typed)
        .filter(|c| catalogue::listed(c, tab, &sought))
        .collect();
    if shown.is_empty() {
        let id = ids::section(PAGE, "Catalog");
        items.push(SettingItem::render(move |_, _, _| {
            states::findable(
                id.clone(),
                states::empty(
                    ids::part(&id, "empty"),
                    IconName::Search,
                    "No match",
                    "Try other words.",
                    None,
                ),
            )
        }));
    }
    for (ix, connector) in shown.into_iter().enumerate() {
        items.push(catalog_row(ix == 0, connector, inputs));
    }
    items
}

fn catalog_search(inputs: &PageInputs) -> SettingItem {
    let (now, view) = (inputs.connectors.search.clone(), inputs.view.clone());
    SettingItem::new(
        "Search the catalog",
        SettingField::input(
            move |_| SharedString::from(now.clone()),
            move |typed: SharedString, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.filter_connectors(Some(typed.to_string()), None);
                    cx.notify();
                });
            },
        ),
    )
    .keywords(["Catalog", "Connectors"])
}

fn catalog_filter(inputs: &PageInputs) -> SettingItem {
    let options = catalogue::tabs()
        .into_iter()
        .map(|tab| (SharedString::from(tab), SharedString::from(tab)))
        .collect();
    let now = match inputs.connectors.category.as_str() {
        "" => catalogue::ALL.to_string(),
        chosen => chosen.to_string(),
    };
    let view = inputs.view.clone();
    SettingItem::new(
        "Category",
        SettingField::dropdown(
            options,
            move |_| SharedString::from(now.clone()),
            move |category: SharedString, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.filter_connectors(None, Some(category.to_string()));
                    cx.notify();
                });
            },
        ),
    )
}

fn catalog_row(first: bool, connector: &'static Connector, inputs: &PageInputs) -> SettingItem {
    let connection = inputs.connectors.from_catalogue(connector.key);
    let state = connection.map(|connection| state_word(connection.state));
    let adding = inputs.connectors.adding.contains(connector.key);
    let usable = inputs.engine.is_some() && !inputs.offline;
    let view = inputs.view.clone();
    let end = move |window: &mut ui::Window, cx: &mut ui::App| {
        let id = entry_id(connector.key);
        let shown = if let Some((word, tone)) = state {
            states::badge("connected", word, tone, cx).into_any_element()
        } else if !connector.available {
            let badge = states::badge("coming-soon", "Coming soon", Tone::Neutral, cx);
            let note = states::why(
                ids::part(&id, "note"),
                badge,
                "Coming soon",
                COMING_SOON,
                window,
                cx,
            );
            states::findable(ids::part(&id, "why"), note).into_any_element()
        } else {
            let view = view.clone();
            Button::new(ids::part(&id, "connect"))
                .label("Connect")
                .small()
                .loading(adding)
                .disabled(adding || !usable)
                .on_click(move |_, window, cx| connect(connector, view.clone(), window, cx))
                .into_any_element()
        };
        let row = states::findable(id, div().child(shown));
        if first {
            states::findable(ids::section(PAGE, "Catalog"), row).into_any_element()
        } else {
            row.into_any_element()
        }
    };
    let failed = inputs
        .connectors
        .failed
        .as_ref()
        .filter(|(key, _)| key == connector.key)
        .map(|(_, why)| why.clone());
    let error = connection.and_then(|connection| connection.error.clone());
    listing::item(
        connector.name,
        failed
            .or(error)
            .unwrap_or_else(|| connector.about.to_string()),
        logo(Some(connector.key)),
        [connector.category.into(), "Catalog".into()],
        end,
    )
}

/// Connect a catalogue entry: ask for its token first where it takes one.
fn connect(
    connector: &'static Connector,
    view: ui::WeakEntity<super::super::Settings>,
    window: &mut ui::Window,
    cx: &mut ui::App,
) {
    if connector.access == Access::Token {
        add_connection::open(view, Kind::Token(connector), window, cx);
        return;
    }
    let Some(add) = connector.add("") else {
        return;
    };
    let _ = view.update(cx, |view, cx| {
        view.add_connection(connector.key.to_string(), add, cx)
            .detach()
    });
}

fn custom(inputs: &PageInputs) -> Vec<SettingItem> {
    let usable = inputs.engine.is_some() && !inputs.offline;
    let view = inputs.view.clone();
    let remote = SettingField::render(move |_, _, _| {
        let view = view.clone();
        Button::new(ids::control(PAGE, "custom.add-remote"))
            .label("Add by address")
            .small()
            .disabled(!usable)
            .on_click(move |_, window, cx| {
                add_connection::open(view.clone(), Kind::Address, window, cx)
            })
    });
    let (view, model) = (inputs.view.clone(), inputs.model.clone());
    let local = SettingItem::render(move |_, _, cx| {
        let view = view.clone();
        // Offered only with developer tools on (Advanced).
        let offered = model.read(cx).flag(DEVELOPER_TABS, false);
        let button = offered.then(|| {
            Button::new(ids::control(PAGE, "custom.add-local"))
                .label("Add a local server")
                .small()
                .disabled(!usable)
                .on_click(move |_, window, cx| {
                    add_connection::open(view.clone(), Kind::Local, window, cx)
                })
        });
        div().children(button)
    });
    vec![
        SettingItem::new("Add a server by address", remote)
            .description("A tool server reached over https, with a token if it needs one.")
            .keywords(["Custom", "Server", "Connectors"]),
        local,
        states::later(
            ids::control(PAGE, "open-bundle-file"),
            "Open a bundle file",
            "Comes in a later version.",
        ),
    ]
}
