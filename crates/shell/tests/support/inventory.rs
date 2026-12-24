// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Settings inventory in `qa/inventory`, read as one list of ids.

use yaml_rust2::{Yaml, YamlLoader};

const STATUSES: &[&str] = &["built", "pending", "kit", "later"];

const FILES: [&str; 6] = [
    "settings.yaml",
    "settings-window.yaml",
    "settings-account.yaml",
    "settings-system.yaml",
    "settings-data.yaml",
    "settings-compute.yaml",
];

fn read(file: &str) -> Yaml {
    let path = format!("{}/../../qa/inventory/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("the inventory reads");
    let mut docs = YamlLoader::load_from_str(&text).expect("the inventory is YAML");
    assert_eq!(docs.len(), 1, "{file} is one document");
    docs.remove(0)
}

/// Every file as one: the later files' screens join the first's.
pub fn inventory() -> Yaml {
    let [first, rest @ ..] = FILES.map(read);
    let Yaml::Hash(mut whole) = first else {
        panic!("the inventory is a map");
    };
    let key = Yaml::String("screens".into());
    let Some(Yaml::Hash(screens)) = whole.get_mut(&key) else {
        panic!("screens");
    };
    for more in rest {
        let more = more["screens"].as_hash().expect("more screens").clone();
        for (name, screen) in more {
            assert!(
                screens.insert(name, screen).is_none(),
                "a screen listed twice"
            );
        }
    }
    Yaml::Hash(whole)
}

/// One listed id, written whole, with its status (`pending` when none is
/// given) and where it applies (`on`).
#[derive(Debug)]
pub struct Item {
    pub id: String,
    pub status: String,
    #[allow(dead_code, reason = "not every test asks where")]
    pub on: Option<String>,
}

/// An id under a screen or sub-page is written after the screen's id and
/// a dot, unless it starts with `settings.` or `rail-`.
fn whole(scope: Option<&str>, id: &str) -> String {
    match scope {
        Some(scope) if !id.starts_with("settings.") && !id.starts_with("rail-") => {
            format!("{scope}.{id}")
        }
        _ => id.to_string(),
    }
}

fn walk(node: &Yaml, scope: Option<&str>, found: &mut Vec<Item>) {
    match node {
        Yaml::Hash(hash) => {
            let field = |key: &str| hash.get(&Yaml::String(key.into())).and_then(Yaml::as_str);
            let own = field("id").map(|id| whole(scope, id));
            if let Some(id) = &own {
                let status = field("status").unwrap_or("pending").to_string();
                assert!(STATUSES.contains(&status.as_str()), "{id}: {status}");
                found.push(Item {
                    id: id.clone(),
                    status,
                    on: field("on").map(str::to_string),
                });
            }
            let scope = own.as_deref().or(scope);
            // A screen that draws its own rows draws its later ones too.
            let later = (field("rows") == Some("own"))
                .then(|| hash.get(&Yaml::String("later".into())))
                .flatten()
                .and_then(Yaml::as_vec);
            for id in later.into_iter().flatten().filter_map(Yaml::as_str) {
                found.push(Item {
                    id: whole(scope, id),
                    status: "later".into(),
                    on: None,
                });
            }
            for (key, value) in hash {
                if key.as_str() != Some("id") {
                    walk(value, scope, found);
                }
            }
        }
        Yaml::Array(list) => list.iter().for_each(|value| walk(value, scope, found)),
        _ => {}
    }
}

/// What the windows around Settings draw.
#[allow(dead_code, reason = "not every test asks for it")]
pub fn app_items() -> Vec<Item> {
    let mut found = Vec::new();
    walk(&read("app.yaml"), None, &mut found);
    assert!(!found.is_empty(), "the inventory lists its items");
    found
}

pub fn items() -> Vec<Item> {
    let mut found = Vec::new();
    walk(&inventory(), None, &mut found);
    assert!(found.len() > 100, "the inventory lists its items");
    found
}
