// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! An app's page, drawn from the list of rows the app hands over: its own
//! groups, what it can reach, the general pages it uses, then what
//! deletes. No app is named here, and nothing here knows one from another.
//!
//! A row reads and writes its setting's slot, in the app's own scope, so
//! it works while the app is not built. Acts and lists need the app
//! (`crate::apps::page`).

use std::rc::Rc;

use isonomic_app::settings::{AnySetting, ChoiceStyle, Control, Group, Row, Setting, Shared};
use serde_json::Value as Json;
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use ui::component::{Disableable as _, Sizable as _};
use ui::extra::segmented_switcher::{Segment, SegmentedSwitcher};
use ui::{App, IntoElement as _, ParentElement as _, SharedString};

use super::super::app_pages::AppPage;
use super::super::{icons, ids, states};
use super::app_fields::{self as fields, Pick, Picks};
use super::{connectors, general, models, shortcuts, slug, PageInputs};

/// What `Settings::page` says of any app's page.
pub const PAGE: &str = "app";

/// The heading of the general pages an app uses.
pub const SHARED: &str = "Set once for every app";

/// The screen of the app `id`, as ids name it: `app.com-isonomic-chat`.
pub fn screen(id: &str) -> String {
    format!("{PAGE}.{}", slug(id))
}

/// The id of the row `row` of the app `id`:
/// `settings.app.com-isonomic-chat.reasoning`.
pub fn row_id(id: &str, row: &str) -> SharedString {
    ids::control(&screen(id), &slug(row))
}

/// The name a row's id ends in: its setting's key, its act's id, or a
/// link's title.
pub fn row_name(row: &Row) -> &'static str {
    match row {
        Row::Act { id, .. } => id,
        Row::Link { title, .. } => title,
        row => row.setting().map_or("", |setting| setting.key()),
    }
}

/// The page of `app`.
pub fn build(app: &AppPage, inputs: &PageInputs, cx: &App) -> SettingPage {
    let mut built = SettingPage::new(app.name.clone())
        .key(app.key())
        .icon(icons::icon(&app.icon))
        // Reset all settings covers it; a page of an app has none.
        .resettable(false);
    let own = app.page.as_ref();
    if let Some(page) = own {
        built = built.description(page.line);
    }
    if let Some(notice) = not_started(app, cx) {
        built = built.group(SettingGroup::new().item(notice));
    }
    let at = Drawn { app, inputs };
    for group in own.iter().flat_map(|page| &page.groups) {
        built = built.group(at.group(group, false, cx));
    }
    if app.access {
        built = built.group(at.reach());
    }
    let shared: Vec<SettingItem> = own
        .iter()
        .flat_map(|page| &page.shares)
        .filter_map(|shared| at.shared(*shared))
        .collect();
    if !shared.is_empty() {
        built = built.group(SettingGroup::new().title(SHARED).items(shared));
    }
    if let Some(last) = own.and_then(|page| page.last.as_ref()) {
        built = built.group(at.group(last, true, cx));
    }
    built
}

/// Said over the page when the app could not be built and a row needs it.
fn not_started(app: &AppPage, cx: &App) -> Option<SettingItem> {
    let tab = app.tab.clone()?;
    if !tab.read(cx).failed() || !app.needs_app() {
        return None;
    }
    let id = row_id(&app.id, "not-started");
    let says = format!("{} didn\u{2019}t start.", app.name);
    Some(SettingItem::render(move |_, _, _| {
        let tab = tab.clone();
        ui::base::v_flex()
            .w_full()
            .gap_2()
            .child(states::findable(
                id.clone(),
                Alert::error("alert", says.clone()),
            ))
            .child(
                Button::new(ids::part(&id, "try-again"))
                    .label("Try again")
                    .small()
                    .outline()
                    .on_click(move |_, window, cx| {
                        tab.update(cx, |tab, cx| tab.build_behind(window, cx))
                    }),
            )
    }))
}

/// What the rows of one page are drawn from.
struct Drawn<'a> {
    app: &'a AppPage,
    inputs: &'a PageInputs,
}

impl Drawn<'_> {
    fn group(&self, group: &Group, last: bool, cx: &App) -> SettingGroup {
        let mut items = Vec::new();
        for row in &group.rows {
            self.row(row, group.title, last, cx, &mut items);
        }
        let built = SettingGroup::new().title(group.title).items(items);
        match group.note {
            Some(note) => built.description(note),
            None => built,
        }
    }

    /// `row`, and the rows inside it that show now.
    fn row(
        &self,
        row: &Row,
        group: &'static str,
        last: bool,
        cx: &App,
        into: &mut Vec<SettingItem>,
    ) {
        let id = row_id(&self.app.id, row_name(row));
        let (item, words) = match row {
            Row::Switch(setting) => (switch(setting), setting.words()),
            Row::With { switch: on, .. } => (switch(on), on.words()),
            Row::Choice { setting, style } => (choice(*setting, *style, &id, cx), setting.words()),
            Row::Time(setting) => (fields::time(setting, id.clone()), setting.words()),
            Row::Amount(setting) => (fields::amount(setting, id.clone()), setting.words()),
            Row::Text { setting, limit } => {
                (fields::text(setting, *limit, id.clone()), setting.words())
            }
            Row::Model {
                setting,
                kind,
                empty,
            } => (
                self.model(setting, kind.capability(), empty, &id, cx),
                setting.words(),
            ),
            Row::List { setting, options } => (self.list(setting, options, &id, cx), setting.words()),
            Row::Link { title, note, link } => (self.link(title, *note, link), &[][..]),
            Row::Act {
                id: act,
                title,
                note,
                button,
            } => (self.act((*act, *title, *button), *note, last, &id, cx), &[][..]),
        };
        // The search finds a row by its title, its second line, its
        // setting's words, its group and its app.
        let words = words.iter().copied().map(SharedString::from);
        let words = words.chain([row.title().into(), group.into(), self.app.name.clone()]);
        into.push(item.keywords(words).id(id));
        if let Row::With { switch, rows } = row {
            if switch.get(cx) {
                for inner in rows {
                    self.row(inner, group, last, cx, into);
                }
            }
        }
    }

    /// A model of the engine's that can do `capability`.
    fn model(
        &self,
        setting: &'static Setting<Option<String>>,
        capability: &str,
        empty: &'static str,
        id: &SharedString,
        cx: &App,
    ) -> SettingItem {
        let picked = setting.get(cx).clone();
        let catalogue = self.inputs.models.catalogue.ready();
        let known = catalogue.is_some();
        let mut usable: Vec<(bool, String, SharedString)> = Vec::new();
        for entry in catalogue.into_iter().flatten() {
            let info = &entry.detail.info;
            let here = super::super::data::installed(entry);
            if info.supports(capability) && (info.remote || here) {
                usable.push((info.remote, info.id.clone(), info.name.clone().into()));
            }
        }
        if known && usable.is_empty() {
            return self.no_models(setting, id);
        }
        let mut picks = vec![Pick::Item(None, empty.into())];
        for (online, heading) in [(false, "On this computer"), (true, "Online")] {
            let mut under = usable.iter().filter(|model| model.0 == online).peekable();
            if under.peek().is_some() {
                picks.push(Pick::Heading(heading));
            }
            picks.extend(under.map(|(_, id, name)| Pick::Item(Some(id.clone()), name.clone())));
        }
        let gone = known
            && picked
                .as_ref()
                .is_some_and(|picked| usable.iter().all(|model| model.1 != *picked));
        let says = match gone {
            true => format!("The model you picked is gone. This uses {empty}."),
            false => setting.help().to_owned(),
        };
        let shown = if gone { None } else { picked };
        let picks = Picks {
            unknown: shown.clone().unwrap_or_default().into(),
            shown,
            picks,
            // Until the engine lists them there is nothing to pick from.
            off: !known,
            busy: false,
        };
        described(
            SettingItem::new(setting.title(), fields::picker(setting, id.clone(), picks)),
            says,
        )
    }

    fn no_models(
        &self,
        setting: &'static Setting<Option<String>>,
        id: &SharedString,
    ) -> SettingItem {
        let (view, id) = (self.inputs.view.clone(), ids::part(id, "open-models"));
        let field = SettingField::render(move |_, _, _| {
            let view = view.clone();
            ui::base::h_flex().gap_2().child("No models yet").child(
                Button::new(id.clone())
                    .label("Models")
                    .small()
                    .outline()
                    .on_click(move |_, _, cx| {
                        let _ = view.update(cx, |view, cx| view.open(models::PAGE, cx));
                    }),
            )
        });
        SettingItem::new(setting.title(), field).description("Get one in Models.")
    }

    /// One of a list the app fills in.
    fn list(
        &self,
        setting: &'static Setting<Option<String>>,
        options: &'static str,
        id: &SharedString,
        cx: &App,
    ) -> SettingItem {
        let tab = self.app.tab.as_ref().map(|tab| tab.read(cx));
        let list = tab.and_then(|tab| tab.list(options));
        let picked = setting.get(cx).clone();
        let mut picks = vec![Pick::Item(None, "None".into())];
        for item in list.into_iter().flatten() {
            picks.push(Pick::Item(
                Some(item.value.clone()),
                item.label.clone().into(),
            ));
        }
        let gone = list.is_some_and(|list| {
            let there = |picked| list.iter().any(|item| item.value == *picked);
            picked.as_ref().is_some_and(|picked| !there(picked))
        });
        let failed = tab.is_none_or(|tab| tab.failed());
        let picks = Picks {
            shown: if gone { None } else { picked },
            picks,
            unknown: "Picked".into(),
            off: list.is_none(),
            busy: list.is_none() && !failed,
        };
        let says = match gone {
            true => "What you picked is no longer there.",
            false => setting.help(),
        };
        described(
            SettingItem::new(setting.title(), fields::picker(setting, id.clone(), picks)),
            says.to_owned(),
        )
    }

    fn link(
        &self,
        title: &'static str,
        note: Option<&'static str>,
        link: &'static str,
    ) -> SettingItem {
        let open = self.app.open_link.clone();
        let item = SettingItem::link(title, move |window, cx| {
            if let Some(open) = &open {
                open(link, window, cx);
            }
        });
        match note {
            Some(note) => item.description(note),
            None => item,
        }
    }

    /// A button the app runs. It is off while the app is being built for
    /// it, and when the app could not be.
    fn act(
        &self,
        (act, title, button): (&'static str, &'static str, &'static str),
        note: Option<&'static str>,
        last: bool,
        id: &SharedString,
        cx: &App,
    ) -> SettingItem {
        let (tab, id) = (self.app.tab.clone(), id.clone());
        let live = tab.as_ref().and_then(|tab| tab.read(cx).row_note(act, cx));
        let field = SettingField::render(move |_, _, cx: &mut App| {
            let app = tab.as_ref().map(|tab| tab.read(cx));
            let waits = app.is_some_and(|app| app.act_waits(act));
            let off = app.is_none_or(|app| app.failed());
            let tab = tab.clone();
            let shown = Button::new(id.clone())
                .label(button)
                .accessibility_label(format!("{title}: {button}"))
                .small()
                .loading(waits)
                .disabled(waits || off)
                .on_click(move |_, window, cx| {
                    if let Some(tab) = &tab {
                        tab.update(cx, |tab, cx| tab.run_act(act, window, cx));
                    }
                });
            match last {
                true => shown.danger(),
                false => shown.outline(),
            }
        });
        let says = live.or(note.map(str::to_owned)).unwrap_or_default();
        described(SettingItem::new(title, field), says)
    }

    /// The way to what the app may be given.
    fn reach(&self) -> SettingGroup {
        let (view, app) = (self.inputs.view.clone(), self.app.id.clone());
        let row = fields::pointer(
            row_id(&self.app.id, "reach"),
            "Folders, web access and approvals".into(),
            "".into(),
            Rc::new(move |_, cx| {
                let app = app.clone();
                let _ = view.update(cx, |view, cx| view.open_app_permissions(app, cx));
            }),
        );
        SettingGroup::new()
            .title(format!("What {} can reach", self.app.name))
            .item(row)
    }

    /// The way to a general page the app uses, with what is set there. The
    /// search leaves it out: it finds the general page itself.
    fn shared(&self, shared: Shared) -> Option<SettingItem> {
        let (page, title, value) = match shared {
            Shared::Models => (models::PAGE, "Models and providers", self.models_words()),
            Shared::Connectors => (connectors::PAGE, "Connectors", self.connectors_words()),
            Shared::Shortcuts => (shortcuts::PAGE, "Keyboard shortcuts", String::new()),
            Shared::SaveFolder => (general::PAGE, "Where apps save files", String::new()),
            // A page this window does not have.
            _ => return None,
        };
        let view = self.inputs.view.clone();
        Some(fields::pointer(
            row_id(&self.app.id, &format!("shared {page}")),
            title.into(),
            value.into(),
            Rc::new(move |_, cx| {
                let _ = view.update(cx, |view, cx| view.open(page, cx));
            }),
        ))
    }

    /// `5 on this computer, 2 providers`; nothing until both are known.
    fn models_words(&self) -> String {
        let models = &self.inputs.models;
        let (Some(here), Some(providers)) = (models.installed(), models.providers.ready()) else {
            return String::new();
        };
        let word = if providers.len() == 1 {
            "provider"
        } else {
            "providers"
        };
        format!("{} on this computer, {} {word}", here.len(), providers.len())
    }

    fn connectors_words(&self) -> String {
        use isonomic_proto::connections::ConnectionState::Ready;
        let Some(list) = self.inputs.connectors.list.ready() else {
            return String::new();
        };
        match list.iter().filter(|one| one.state == Ready).count() {
            0 => "None connected".into(),
            some => format!("{some} connected"),
        }
    }
}

/// `item` with its second line, where there is one.
fn described(item: SettingItem, says: String) -> SettingItem {
    match says.is_empty() {
        true => item,
        false => item.description(SharedString::from(says)),
    }
}

fn switch(setting: &'static Setting<bool>) -> SettingItem {
    let field = SettingField::switch(
        move |cx| *setting.get(cx),
        move |on, cx| {
            let _ = setting.set(on, cx);
        },
    );
    described(
        SettingItem::new(setting.title(), field),
        setting.help().to_owned(),
    )
}

fn choice(
    setting: &'static dyn AnySetting,
    style: ChoiceStyle,
    id: &SharedString,
    cx: &App,
) -> SettingItem {
    let Control::Choice(choices) = setting.control() else {
        // `check_page` keeps this out of an app.
        return SettingItem::new(setting.title(), SettingField::render(|_, _, _| ui::div()));
    };
    let kept = move |cx: &App| {
        let shown = setting.get_json(cx).unwrap_or(setting.default_json());
        shown.as_str().unwrap_or_default().to_owned()
    };
    let item = match style {
        ChoiceStyle::Dropdown => {
            let options = choices
                .iter()
                .map(|(value, label)| ((*value).into(), (*label).into()))
                .collect();
            let field = SettingField::dropdown(
                options,
                move |cx| kept(cx).into(),
                move |value: SharedString, cx| {
                    let _ = setting.set_json(&Json::String(value.to_string()), cx);
                },
            );
            SettingItem::new(setting.title(), field)
        }
        ChoiceStyle::Segmented => {
            let now = kept(cx);
            let at = choices.iter().position(|(value, _)| *value == now);
            let id = ids::part(id, "segments");
            let field = SettingField::render(move |_, _, _| {
                let segments = choices
                    .iter()
                    .map(|(_, label)| Segment::new(*label))
                    .collect();
                SegmentedSwitcher::new(id.clone(), segments, at.unwrap_or(0))
                    .label(setting.title())
                    .on_select(move |ix, _, cx| {
                        let _ = setting.set_json(&Json::String(choices[ix].0.to_owned()), cx);
                    })
                    .into_any_element()
            });
            SettingItem::new(setting.title(), field)
        }
    };
    described(item, setting.help().to_owned())
}
