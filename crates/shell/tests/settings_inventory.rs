// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Settings inventory (`qa/inventory/settings.yaml`, with Keyboard
//! shortcuts and Notifications in `settings-window.yaml`, Account and
//! Devices & sync in `settings-account.yaml`, and the screens from
//! Privacy & safety on in `settings-system.yaml`), read as YAML,
//! says what Settings draws: every page and section under the id it
//! carries, every id `settings::ids` builds, and every id marked
//! `status: built` drawn on the page that holds it.

// The scripted account port exists only with debug assertions.
#![cfg(debug_assertions)]

extern crate ui as gpui;

use std::collections::BTreeSet;
use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::MemorySettings;
use isonomic_client::Live;
use isonomic_proto::connections::Connection;
use isonomic_proto::identity::KitStatus;
use isonomic_proto::models::CatalogueEntry;
use isonomic_proto::providers::ModelProvider;
use shell::logs::LogSource;
use shell::settings::engine::SettingsEngine;
use shell::settings::pages::connectors::DEVELOPER_TABS;
use shell::settings::pages::{app_page, slug};
use shell::settings::{ids, nav, Settings};
use tokio::sync::watch;
use ui::test::{TestQueryExt as _, TestWindowExt as _};
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, ElementId, Entity, Point, TestAppContext,
    WindowBounds, WindowOptions,
};
use yaml_rust2::Yaml;

#[path = "support/settings_fake.rs"]
mod fake;

#[path = "support/inventory.rs"]
mod listing;

use listing::{inventory, items, Item};

/// The keys of the screens that draw their own rows (`rows: own`).
fn own_rows(inventory: &Yaml) -> BTreeSet<String> {
    let screens = inventory["screens"].as_hash().expect("screens");
    screens
        .iter()
        .filter(|(_, screen)| screen["rows"].as_str() == Some("own"))
        .filter_map(|(key, _)| key.as_str().map(str::to_string))
        .collect()
}

/// Whether `id` is one `pattern` stands for. `{row}` and `{call}` stand
/// for a whole id of their own; any other `{x}` (a page, a section, a
/// model) for one part of an id, with no dot in it.
fn matches(pattern: &str, id: &str) -> bool {
    let Some(open) = pattern.find('{') else {
        return pattern == id;
    };
    let close = pattern[open..].find('}').expect("a closed {x}") + open;
    let whole_id = matches!(&pattern[open..=close], "{row}" | "{call}");
    let (head, tail) = (&pattern[..open], &pattern[close + 1..]);
    let Some(rest) = id.strip_prefix(head) else {
        return false;
    };
    (1..=rest.len()).any(|n| {
        rest.is_char_boundary(n)
            && (whole_id || !rest[..n].contains('.'))
            && matches(tail, &rest[n..])
    })
}

fn listed(items: &[Item], id: &str) -> bool {
    items.iter().any(|item| matches(&item.id, id))
}

#[test]
fn the_inventory_lists_every_page_as_settings_has_it() {
    let inventory = inventory();
    let screens = inventory["screens"].as_hash().expect("screens");
    // The apps' pages are one screen more.
    assert_eq!(screens.len(), nav::pages().count() + 1, "one screen a page");
    let app = inventory["screens"][app_page::PAGE]["id"].as_str();
    let drawn = ids::page(&app_page::screen("com.example.notes"));
    assert!(app.is_some_and(|app| matches(app, &drawn)), "{app:?}");
    for page in nav::pages() {
        let screen = &inventory["screens"][page.key];
        assert_eq!(
            screen["id"].as_str(),
            Some(ids::page(page.key).as_ref()),
            "{} is in the inventory under its id",
            page.key
        );
        let listed: Vec<&str> = screen["sections"]
            .as_vec()
            .unwrap_or_else(|| panic!("{} lists its sections", page.key))
            .iter()
            .filter_map(Yaml::as_str)
            .collect();
        let built: Vec<String> = page.sections.iter().map(|title| slug(title)).collect();
        assert_eq!(listed, built, "the sections of {}", page.key);
        let tabs: Vec<&str> = screen["tabs"]
            .as_hash()
            .map(|tabs| {
                // A tab marked pending is planned, not drawn yet.
                tabs.iter()
                    .filter(|(_, status)| status.as_str() != Some("pending"))
                    .filter_map(|(tab, _)| tab.as_str())
                    .collect()
            })
            .unwrap_or_default();
        let built: Vec<String> = page.tabs.iter().map(|tab| slug(tab)).collect();
        assert_eq!(tabs, built, "the tabs of {}", page.key);
    }
    let later: Vec<&str> = inventory["later-pages"]
        .as_vec()
        .expect("later-pages")
        .iter()
        .filter_map(Yaml::as_str)
        .collect();
    assert_eq!(later, nav::LATER);
}

#[test]
fn every_id_settings_builds_is_in_the_inventory() {
    let items = items();
    let mut built = vec![
        ("AREA", ids::AREA.to_string()),
        ("WINDOW", ids::WINDOW.to_string()),
        ("SAVE_FAILED", ids::SAVE_FAILED.to_string()),
    ];
    for page in nav::pages() {
        built.push(("page", ids::page(page.key).to_string()));
        let offline = ids::offline(page.key);
        built.push(("part", ids::part(&offline, "alert").to_string()));
        built.push(("part", ids::part(&offline, "open-engine").to_string()));
        built.push(("offline", offline.to_string()));
        for title in page.sections {
            let section = ids::section(page.key, title);
            built.push(("part", ids::part(&section, "panel").to_string()));
            built.push(("section", section.to_string()));
        }
    }
    built.push((
        "control",
        ids::control("account", "recovery-kit").to_string(),
    ));
    for (_, id) in &built {
        assert!(listed(&items, id), "{id} is not in the inventory");
    }
    // A new id in ids.rs is added to the list above, and so to the
    // inventory.
    let source = include_str!("../src/settings/ids.rs");
    let named: BTreeSet<&str> = source
        .lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let rest = line
                .strip_prefix("pub fn ")
                .or_else(|| line.strip_prefix("pub const "))?;
            rest.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .next()
        })
        .collect();
    let checked: BTreeSet<&str> = built.iter().map(|(name, _)| *name).collect();
    assert_eq!(named, checked, "every id ids.rs builds is checked");
}

#[test]
fn the_pattern_rule_is_strict() {
    assert!(matches(
        "settings.{page}.offline",
        "settings.models.offline"
    ));
    assert!(matches("{row}.why", "settings.account.recovery-kit.why"));
    assert!(!matches("settings.{page}.offline", "settings..offline"));
    assert!(!matches("settings.{page}", "settings.models.offline.x"));
    assert!(matches("settings.{page}", "settings.models"));
}

/// The engine, never reached.
struct Engine {
    live: watch::Receiver<Live>,
}

impl SettingsEngine for Engine {
    fn live(&self) -> watch::Receiver<Live> {
        self.live.clone()
    }

    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        Box::pin(async { Ok(KitStatus::default()) })
    }

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    // The lists are never answered: connected, their rows stay loading.
    fn catalogue(&self) -> BoxFuture<'static, Result<Vec<CatalogueEntry>, String>> {
        Box::pin(futures::future::pending())
    }

    fn providers(&self) -> BoxFuture<'static, Result<Vec<ModelProvider>, String>> {
        Box::pin(futures::future::pending())
    }

    fn connections(&self) -> BoxFuture<'static, Result<Vec<Connection>, String>> {
        Box::pin(futures::future::pending())
    }
}

impl LogSource for Engine {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

fn open(
    cx: &mut TestAppContext,
    engine: Option<Arc<dyn SettingsEngine>>,
) -> (AnyWindowHandle, Entity<Settings>) {
    let opened = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                // Tall enough that every section of the longest page is
                // drawn without scrolling.
                size: size(px(1376.), px(4000.)),
            })),
            ..Default::default()
        };
        let store = Arc::new(MemorySettings::default());
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| Settings::new(store, engine, cx))
        })
        .expect("open test window")
    });
    opened.1.update(cx, |view, cx| {
        view.show_left_out(cx);
        view.refresh(cx);
    });
    cx.run_until_parked();
    opened
}

/// Every id under `settings` drawn on any page and tab of `view`.
fn drawn(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    view: &Entity<Settings>,
) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let selection = view.read_with(cx, |view, _| view.selection().clone());
    for (page_ix, page) in nav::pages().enumerate() {
        for tab_ix in 0..page.tabs.len().max(1) {
            assert!(view.update(cx, |view, cx| view.open(page.key, cx)));
            selection.update(cx, |selection, cx| {
                selection.select_tab(page_ix, tab_ix, cx)
            });
            cx.run_until_parked();
            found.extend(drawn_now(cx, window));
        }
    }
    found
}

/// Every id under `settings` drawn now.
fn drawn_now(cx: &mut TestAppContext, window: AnyWindowHandle) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        // An element is drawn when it, or one inside it, is found.
        for element in window.elements() {
            for id in element.path() {
                if let ElementId::Name(name) = id {
                    if name == ids::AREA || name.starts_with("settings.") {
                        found.insert(name.to_string());
                    }
                }
            }
        }
    })
    .unwrap();
    found
}

/// The concrete ids a built item stands for, page by page; `None` for an
/// item whose `{x}` is a row or call of its own.
fn expand(item: &Item, own: &BTreeSet<String>) -> Option<Vec<String>> {
    if !item.id.contains("{page}") {
        return (!item.id.contains('{')).then(|| vec![item.id.clone()]);
    }
    let mut ids = Vec::new();
    for page in nav::pages() {
        if item.on.as_deref() == Some("engine pages") && !page.engine {
            continue;
        }
        let id = item.id.replace("{page}", page.key);
        if id.contains("{section}") && own.contains(page.key) {
            // The page draws its own rows, not the shared sections.
            continue;
        }
        if id.contains("{section}") {
            ids.extend(
                page.sections
                    .iter()
                    .map(|t| id.replace("{section}", &slug(t))),
            );
        } else {
            ids.push(id);
        }
    }
    Some(ids)
}

#[ui::test]
fn every_built_id_is_drawn_and_every_drawn_id_is_listed(cx: &mut TestAppContext) {
    let (_tell, live) = watch::channel(Live::default());
    let engine: Arc<dyn SettingsEngine> = Arc::new(Engine { live });
    let (window, view) = open(cx, Some(engine));
    let mut drawn = drawn(cx, window, &view);
    // Connected, with lists not answered yet: their rows are loading.
    let (_waits, live) = fake::connected();
    let (window, view) = open(cx, Some(Arc::new(Engine { live })));
    drawn.extend(self::drawn(cx, window, &view));
    let (window, view) = open(cx, None);
    drawn.extend(self::drawn(cx, window, &view));
    // A change that could not be saved.
    view.update(cx, |view, cx| {
        view.model()
            .update(cx, |model, cx| model.write_failed(None, "full".into(), cx))
    });
    drawn.extend(drawn_now(cx, window));
    // Models and Connectors with their lists filled, empty, from an engine
    // too old to answer, and from one that cannot test a provider or count
    // what was sent; and one connection's sub-page.
    let (_kept, live) = fake::connected();
    let every = [
        fake::Lists::Filled,
        fake::Lists::Empty,
        fake::Lists::Old,
        fake::Lists::Partial,
    ];
    for lists in every {
        let engine: Arc<dyn SettingsEngine> = Arc::new(fake::Fake {
            live: live.clone(),
            lists,
        });
        let (window, view) = open(cx, Some(engine));
        view.update(cx, |view, cx| {
            view.model().update(cx, |model, cx| {
                model.set(DEVELOPER_TABS, serde_json::Value::Bool(true), cx)
            })
        });
        if lists != fake::Lists::Empty {
            view.update(cx, fake::window_parts);
        }
        cx.run_until_parked();
        drawn.extend(self::drawn(cx, window, &view));
        if lists == fake::Lists::Filled {
            view.update(cx, |view, cx| view.open("connectors", cx));
            drawn_now(cx, window);
            view.update(cx, |view, cx| view.open_connection("tracker".into(), cx));
            cx.run_until_parked();
            drawn.extend(drawn_now(cx, window));
            // Compute with a model picked for the inspector.
            view.update(cx, |view, cx| {
                view.open("compute", cx);
                view.pick_on_compute(Some("small".into()), cx);
            });
            cx.run_until_parked();
            view.update(cx, |view, cx| {
                // The view kept from the pass above is List.
                let ix = nav::index("compute").expect("compute");
                view.selection()
                    .update(cx, |selection, cx| selection.select_tab(ix, 0, cx));
            });
            cx.run_until_parked();
            drawn.extend(drawn_now(cx, window));
        }
        // An app's page and the sub-pages of Privacy & permissions; Capsule &
        // storage's and Dictionary's, and their dialogs.
        if lists != fake::Lists::Empty {
            drawn.extend(fake::sub_pages(cx, window, &view, drawn_now));
            drawn.extend(fake::data_pages(cx, window, &view, drawn_now));
        }
    }
    // Account signed in through the scripted port, and each of its dialogs.
    for scripted in fake::signed_in() {
        let engine: Arc<dyn SettingsEngine> = Arc::new(fake::Fake {
            live: live.clone(),
            lists: fake::Lists::Filled,
        });
        let (window, view) = open(cx, Some(engine));
        view.update(cx, |view, cx| view.set_account_port(scripted, cx));
        cx.run_until_parked();
        drawn.extend(self::drawn(cx, window, &view));
        drawn.extend(fake::account_dialogs(cx, window, &view, drawn_now));
    }

    let items = items();
    let own = own_rows(&inventory());
    let mut wrong = Vec::new();
    for id in &drawn {
        if !listed(&items, id) {
            wrong.push(format!("{id} is drawn but not in the inventory"));
        }
    }
    let built_ids: BTreeSet<&str> = items
        .iter()
        .filter(|item| item.status == "built")
        .map(|item| item.id.as_str())
        .collect();
    for item in items.iter().filter(|item| item.status == "built") {
        // The bar's gear is drawn by the window, outside Settings.
        if item.id.starts_with("bar-") {
            continue;
        }
        match expand(item, &own) {
            Some(ids) => {
                for id in ids {
                    // A section the page draws itself has no empty panel.
                    let own_row = id
                        .strip_suffix(".panel")
                        .is_some_and(|section| built_ids.contains(section));
                    if !own_row && !drawn.contains(&id) {
                        wrong.push(format!("{id} is marked built but is not drawn"));
                    }
                }
            }
            None => {
                if !drawn.iter().any(|id| matches(&item.id, id)) {
                    wrong.push(format!("nothing drawn is a {}, marked built", item.id));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
