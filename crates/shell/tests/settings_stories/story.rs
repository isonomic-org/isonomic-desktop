// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The story files in `qa/stories` and the fixtures they start from in
//! `qa/fixtures`, read as YAML: Settings in the folder `settings`, the
//! windows around it in `app`.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use shell::connectors::{Access, Endpoint, CONNECTORS};
use yaml_rust2::{Yaml, YamlLoader};

/// The layer that runs here: headless, over stand-ins. The others run in
/// the real app on a Mac.
pub const HERE: &str = "l1";
/// What a story can be tagged with.
const TAGS: &[&str] = &[
    "later",
    "not-available",
    "visual",
    "a11y",
    "smoke",
    "break-it",
];
const LAYERS: &[&str] = &["l1", "l2", "l3"];

#[derive(Debug, Clone)]
pub struct Story {
    pub id: String,
    pub title: String,
    pub page: String,
    /// The inventory's ids this story covers, with the states of each.
    pub covers: Vec<(String, Vec<String>)>,
    pub layer: String,
    pub fixture: String,
    /// What this story changes in its fixture.
    pub given: Value,
    pub tags: Vec<String>,
    /// Why it cannot run yet.
    pub blocked: Option<String>,
    /// What the window gets wrong today: the story fails until that is
    /// put right, and says so when it no longer fails.
    pub known: Option<Known>,
    pub steps: Vec<Value>,
    /// What holds behind the window once the steps are done.
    pub backend: Vec<Value>,
}

/// A fault of the window that a story shows.
#[derive(Debug, Clone)]
pub struct Known {
    /// What is wrong.
    pub why: String,
    /// What the story's failure says while it is. Any other failure is a
    /// new one.
    pub fails: String,
}

/// `value` is a map of nothing but `known`: a word misspelt here would
/// otherwise be left out in silence.
pub fn only(value: &Value, what: &str, known: &[&str]) -> Result<(), String> {
    let map = value.as_object().into_iter().flatten();
    match map
        .map(|(key, _)| key)
        .find(|k| !known.contains(&k.as_str()))
    {
        Some(odd) => Err(format!("{what} has no {odd:?}; it has {known:?}")),
        None => Ok(()),
    }
}

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../qa")
}

fn json_of(yaml: &Yaml) -> Result<Value, String> {
    Ok(match yaml {
        Yaml::Null => Value::Null,
        Yaml::Boolean(value) => json!(value),
        Yaml::Integer(value) => json!(value),
        Yaml::Real(text) => json!(text.parse::<f64>().map_err(|e| format!("{text}: {e}"))?),
        Yaml::String(text) => json!(text),
        Yaml::Array(list) => Value::Array(list.iter().map(json_of).collect::<Result<_, _>>()?),
        Yaml::Hash(hash) => {
            let mut map = Map::new();
            for (key, value) in hash {
                let key = key.as_str().ok_or_else(|| format!("{key:?} is no key"))?;
                map.insert(key.to_string(), json_of(value)?);
            }
            Value::Object(map)
        }
        other => return Err(format!("{other:?} is not used here")),
    })
}

pub fn read(path: &Path) -> Result<Value, String> {
    let said = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let text = std::fs::read_to_string(path).map_err(|e| said(&e))?;
    let docs = YamlLoader::load_from_str(&text).map_err(|e| said(&e))?;
    match &docs[..] {
        [one] => json_of(one).map_err(|e| said(&e)),
        _ => Err(said(&"not one document")),
    }
}

/// `more` put over `base`: maps field by field, anything else whole.
pub fn over(base: &mut Value, more: &Value) {
    match (base, more) {
        (Value::Object(base), Value::Object(more)) => {
            for (key, value) in more {
                over(base.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (base, more) => *base = more.clone(),
    }
}

/// The fixture called `name`, over the one it says it starts from.
pub fn fixture(name: &str) -> Result<Value, String> {
    let place = |area| root().join(format!("fixtures/{area}/{name}.yaml"));
    let app = Some(place("app")).filter(|path| path.exists());
    let mut own = read(&app.unwrap_or_else(|| place("settings")))?;
    let from = own.as_object_mut().and_then(|own| own.remove("from"));
    match from.as_ref().and_then(Value::as_str) {
        Some(from) => {
            let mut whole = fixture(from)?;
            over(&mut whole, &own);
            Ok(whole)
        }
        None => Ok(own),
    }
}

fn text(value: &Value, key: &str) -> Option<String> {
    value[key].as_str().map(str::to_string)
}

fn texts(value: &Value) -> Vec<String> {
    let list = value.as_array().into_iter().flatten();
    list.filter_map(|one| one.as_str().map(str::to_string))
        .collect()
}

/// What a fixture holds.
const GIVEN: &[&str] = &[
    "engine",
    "account",
    "apps",
    "files",
    "first_use",
    "login",
    "reports",
    "shortcuts",
    "store",
    "system",
    "tabs",
    "updates",
    "window",
];

const FIELDS: &[&str] = &[
    "id", "title", "covers", "layer", "fixture", "given", "tags", "blocked", "known", "steps",
    "backend", "sizes",
];

/// The sizes a window is used at: each its name, the window, the size of
/// its text and its theme. `w3` is the smallest it can be made, with the
/// largest text; `w6` is half of an ordinary laptop's screen.
const SIZES: [(&str, [u32; 2], u32, &str); 7] = [
    ("w1", [1440, 900], 16, "light"),
    ("w2", [900, 700], 16, "dark"),
    ("w3", [720, 600], 24, "light"),
    ("w4", [1920, 1200], 16, "light"),
    ("w5", [3440, 1440], 16, "light"),
    ("w6", [720, 900], 24, "dark"),
    ("w7", [1440, 900], 13, "light"),
];

/// `story` once for each size, set before its first step. The faults of
/// some sizes only are in `known_at`, by the size's name.
fn at_every_size(story: &Value) -> Result<Vec<Value>, String> {
    let id = text(story, "id").unwrap_or_default();
    let mut known = story["known_at"].clone();
    let mut each = Vec::new();
    for (name, size, text_size, theme) in SIZES {
        let mut one = story.clone();
        let fields = one.as_object_mut().ok_or("a story is a map")?;
        fields.remove("known_at");
        fields.insert("id".into(), json!(format!("{id}@{name}")));
        if let Some(fault) = known.as_object_mut().and_then(|known| known.remove(name)) {
            fields.insert("known".into(), fault);
        }
        let window = json!({"window": {"size": size, "text_size": text_size, "theme": theme}});
        let steps = fields.get_mut("steps").and_then(Value::as_array_mut);
        steps.ok_or(format!("{id} has no steps"))?.insert(0, window);
        each.push(one);
    }
    match known.as_object().and_then(|left| left.keys().next()) {
        Some(odd) => Err(format!("{id}: `known_at` has no size {odd:?}")),
        None => Ok(each),
    }
}

fn story(value: &Value, page: &str, fixture: &str) -> Result<Story, String> {
    let id = text(value, "id").ok_or_else(|| format!("a story with no id: {value}"))?;
    let map = value.as_object().ok_or("a story is a map")?;
    if let Some(odd) = map.keys().find(|key| !FIELDS.contains(&key.as_str())) {
        return Err(format!("{id}: a story has no {odd:?}"));
    }
    let covers = value["covers"]
        .as_object()
        .ok_or(format!("{id} covers nothing"))?;
    let layer = text(value, "layer").unwrap_or(HERE.into());
    if !LAYERS.contains(&layer.as_str()) {
        return Err(format!("{id}: no layer {layer:?}"));
    }
    let steps = value["steps"].as_array().cloned().unwrap_or_default();
    let blocked = text(value, "blocked");
    if steps.is_empty() && blocked.is_none() {
        return Err(format!("{id} has no steps and does not say why"));
    }
    only(&value["given"], &format!("{id}: `given`"), GIVEN)?;
    let tags = texts(&value["tags"]);
    if let Some(odd) = tags.iter().find(|tag| !TAGS.contains(&tag.as_str())) {
        return Err(format!("{id}: no tag {odd:?}"));
    }
    let known = match &value["known"] {
        Value::Null => None,
        known => {
            let [why, fails] =
                ["why", "fails"].map(|key| text(known, key).filter(|words| !words.is_empty()));
            let (Some(why), Some(fails)) = (why, fails) else {
                return Err(format!("{id}: `known` says `why` and how it `fails`"));
            };
            Some(Known { why, fails })
        }
    };
    Ok(Story {
        title: text(value, "title").ok_or(format!("{id} has no title"))?,
        page: page.to_string(),
        covers: covers
            .iter()
            .map(|(id, s)| (id.clone(), texts(s)))
            .collect(),
        layer,
        fixture: text(value, "fixture").unwrap_or(fixture.to_string()),
        given: value["given"].clone(),
        tags,
        blocked,
        known,
        steps,
        backend: value["backend"].as_array().cloned().unwrap_or_default(),
        id,
    })
}

/// The story files, by name.
pub fn files() -> Vec<PathBuf> {
    fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|e| e == "yaml") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    for area in ["app", "settings"] {
        walk(&root().join("stories").join(area), &mut found);
    }
    found.sort();
    found
}

/// The catalogue's entries by how they are connected, so that a story names
/// `$token-1`, the first entry that takes a token, and not a service:
/// `$browser-1` signs in through the browser, `$open-1` asks nothing and
/// `$soon-1` is not offered yet. `$token-1.name` is its name on the page.
fn entries() -> Vec<(String, &'static str)> {
    let mut found = Vec::new();
    let mut count = [0; 4];
    for entry in CONNECTORS.iter().filter(|c| c.endpoint != Endpoint::Typed) {
        let (nth, kind) = match (entry.available, entry.access) {
            (false, _) => (3, "soon"),
            (_, Access::Token) => (0, "token"),
            (_, Access::Browser) => (1, "browser"),
            (_, Access::Open) => (2, "open"),
        };
        count[nth] += 1;
        let place = format!("${kind}-{}", count[nth]);
        found.push((format!("{place}.name"), entry.name));
        found.push((format!("{place}.about"), entry.about));
        found.push((place, entry.key));
    }
    // The key a shortcut is held with, as the keyboard has it.
    let command = if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl"
    };
    found.push(("$command".into(), command));
    // `$soon-12` before `$soon-1`.
    found.sort_by_key(|(place, _)| std::cmp::Reverse(place.len()));
    found
}

fn fill(value: &mut Value, entries: &[(String, &'static str)]) {
    let fill_text = |text: &mut String| {
        for (place, with) in entries
            .iter()
            .filter(|_| text.contains('$'))
            .collect::<Vec<_>>()
        {
            *text = text.replace(place.as_str(), with);
        }
    };
    match value {
        Value::String(text) => fill_text(text),
        Value::Array(list) => list.iter_mut().for_each(|one| fill(one, entries)),
        Value::Object(map) => map.values_mut().for_each(|one| fill(one, entries)),
        _ => {}
    }
}

/// Every story, or what is wrong with the files.
pub fn all() -> Result<Vec<Story>, String> {
    let mut stories = Vec::new();
    let entries = entries();
    for path in files() {
        let mut file = read(&path)?;
        fill(&mut file, &entries);
        let said = |e: String| format!("{}: {e}", path.display());
        let page = text(&file, "page").ok_or_else(|| said("names no page".into()))?;
        let fixture = text(&file, "fixture").unwrap_or("defaults".into());
        let list = file["stories"].as_array().filter(|list| !list.is_empty());
        for one in list.ok_or_else(|| said("holds no `stories`".into()))? {
            let each = match one["sizes"].as_str() {
                Some("all") => at_every_size(one).map_err(said)?,
                None if one["sizes"].is_null() => vec![one.clone()],
                _ => return Err(said("`sizes` is `all`".into())),
            };
            for one in each {
                stories.push(story(&one, &page, &fixture).map_err(said)?);
            }
        }
    }
    Ok(stories)
}
