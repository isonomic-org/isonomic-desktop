// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a frame shows, as the automation port lists it, and finding things
//! in it. A target is an id, or a role with a name, or drawn text; never a
//! place on the screen.
//!
//! An id often names a row, which has no node of its own: it is found when
//! something inside it is, its text is all the text drawn in it, and
//! pressing it presses the one control it holds.

use serde_json::{json, Value};

use crate::paint::Run;

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Its ids from the window down, as the port writes them.
    pub path: String,
    pub role: String,
    pub name: Option<String>,
    pub value: Option<String>,
    pub description: Option<String>,
    pub state: Value,
    pub bounds: [f64; 4],
    pub actions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub path: String,
    pub text: String,
    pub bounds: [f64; 4],
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    /// The text the window's components say they draw.
    pub texts: Vec<Text>,
    /// Every word the frame painted, where frames are read.
    pub painted: Option<Vec<Run>>,
}

/// What a story points at.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub id: Option<String>,
    pub role: Option<String>,
    pub name: Option<String>,
    pub text: Option<String>,
    pub within: Vec<String>,
}

/// Roles a person works with the pointer or the keyboard.
pub const CONTROLS: &[&str] = &[
    "Button",
    "Switch",
    "CheckBox",
    "RadioButton",
    "ComboBox",
    "EditableComboBox",
    "TextInput",
    "MultilineTextInput",
    "PasswordInput",
    "SearchInput",
    "SpinButton",
    "Slider",
    "Tab",
    "Link",
    "MenuItem",
    "ListBoxOption",
];

fn text_of(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn bounds_of(value: &Value) -> [f64; 4] {
    ["x", "y", "w", "h"].map(|key| value[key].as_f64().unwrap_or(0.))
}

/// `path` without the number the port adds to the second of two equal ids.
fn plain(path: &str) -> String {
    let ids = path.split('/');
    let ids: Vec<&str> = ids
        .map(|id| id.split('#').next().unwrap_or_default())
        .collect();
    ids.join("/")
}

impl Tree {
    /// From the port's answer to `tree` with `texts`.
    pub fn new(answer: &Value, painted: Option<Vec<Run>>) -> Self {
        fn walk(list: &Value, into: &mut Vec<Node>) {
            for node in list.as_array().into_iter().flatten() {
                into.push(Node {
                    path: text_of(&node["path"]).unwrap_or_default(),
                    role: text_of(&node["role"]).unwrap_or_default(),
                    name: text_of(&node["name"]),
                    value: text_of(&node["value"]),
                    description: text_of(&node["description"]),
                    state: node["state"].clone(),
                    bounds: bounds_of(&node["bounds"]),
                    actions: node["actions"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(text_of)
                        .collect(),
                });
                walk(&node["children"], into);
            }
        }
        let mut nodes = Vec::new();
        walk(&answer["nodes"], &mut nodes);
        let texts = answer["texts"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|text| Text {
                path: text_of(&text["path"]).unwrap_or_default(),
                text: text_of(&text["text"]).unwrap_or_default(),
                bounds: bounds_of(&text["bounds"]),
                visible: text["visible"].as_bool().unwrap_or(false),
            })
            .collect();
        Self {
            nodes,
            texts,
            painted,
        }
    }

    /// Every node `target` names, or, for an id, every node inside it.
    pub fn nodes(&self, target: &Target) -> Vec<&Node> {
        self.nodes
            .iter()
            .filter(|node| target.holds(&node.path))
            .filter(|node| {
                let role = target.role.as_deref();
                role.is_none_or(|role| node.role.eq_ignore_ascii_case(role))
            })
            .filter(|node| {
                let name = target.name.as_deref();
                name.is_none_or(|name| node.name.as_deref() == Some(name))
            })
            .filter(|node| {
                let text = target.text.as_deref();
                text.is_none_or(|text| node.name.as_deref() == Some(text))
            })
            .collect()
    }

    /// Every text drawn in `target`.
    pub fn texts(&self, target: &Target) -> Vec<&Text> {
        if target.role.is_some() || target.name.is_some() {
            let inside: Vec<String> = self
                .nodes(target)
                .iter()
                .map(|node| format!("{}/", node.path))
                .collect();
            let held = |text: &&Text| inside.iter().any(|path| text.path.starts_with(path));
            return self.texts.iter().filter(held).collect();
        }
        self.texts
            .iter()
            .filter(|text| target.holds(&text.path))
            .filter(|text| target.text.as_deref().is_none_or(|t| text.text == t))
            .collect()
    }

    /// Every run painted in the part of the window that `target` takes up.
    pub fn painted(&self, target: &Target) -> Vec<&Run> {
        let words = target.text.as_deref().unwrap_or_default();
        let all = self.painted.iter().flatten();
        let all = all.filter(|run| holds_words(&run.text, words));
        let anywhere = target.id.is_none() && target.within.is_empty();
        if anywhere && target.role.is_none() && target.name.is_none() {
            return all.collect();
        }
        let around = Target {
            text: None,
            ..target.clone()
        };
        let nodes = self.nodes(&around);
        let parts: Vec<[f64; 4]> = nodes.iter().map(|node| node.bounds).collect();
        // A dialog's node is as large as the window: its words are those
        // in front of its veil.
        let dialog = target.role.as_deref() == Some("Dialog");
        let held = |run: &&Run| {
            if dialog && run.veiled {
                return false;
            }
            let [x, y, w, h] = run.bounds;
            let (x, y) = (x + w / 2., y + h / 2.);
            let within = |b: &[f64; 4]| {
                (b[0]..=b[0] + b[2]).contains(&x) && (b[1]..=b[1] + b[3]).contains(&y)
            };
            parts.iter().any(within)
        };
        all.filter(held).collect()
    }

    pub fn present(&self, target: &Target) -> bool {
        let words = target.text.is_some() && !self.painted(target).is_empty();
        words || !self.nodes(target).is_empty() || !self.texts(target).is_empty()
    }

    /// All that `target` says: its drawn text, and what its nodes say.
    pub fn said(&self, target: &Target) -> String {
        let mut said: Vec<&str> = Vec::new();
        for text in self.texts(target) {
            said.push(&text.text);
        }
        for run in self.painted(target) {
            said.push(&run.text);
        }
        for node in self.nodes(target) {
            for more in [&node.name, &node.value, &node.description] {
                said.extend(more.as_deref());
            }
        }
        said.join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The one control of `target`, or the first node of it when it is none.
    pub fn control_or_node(&self, target: &Target) -> Result<&Node, String> {
        self.control(target)
            .or_else(|why| self.nodes(target).first().copied().ok_or(why))
    }

    /// The one node of `target` that is worked: the node itself when it is
    /// a control, else the one control inside it.
    pub fn control(&self, target: &Target) -> Result<&Node, String> {
        let nodes = self.nodes(target);
        let controls: Vec<&Node> = nodes
            .iter()
            .copied()
            .filter(|node| CONTROLS.contains(&node.role.as_str()))
            .collect();
        let own = |node: &&&Node| target.id.as_deref().is_some_and(|id| node.ends_with(id));
        if let Some(node) = controls.iter().find(own) {
            return Ok(node);
        }
        // A control drawn inside another (a picker's arrow) is not a
        // second one.
        let outer: Vec<&Node> = controls
            .iter()
            .copied()
            .filter(|node| !controls.iter().any(|other| node.inside(other)))
            .collect();
        match outer[..] {
            [one] => Ok(one),
            [] => Err(format!("{} holds no control", target.words())),
            _ => Err(format!(
                "{} holds {} controls: {}",
                target.words(),
                outer.len(),
                outer
                    .iter()
                    .map(|node| node.words())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }
}

/// Whether `text` holds `words`, whole ones: "Mode" is not in "Models".
fn holds_words(text: &str, words: &str) -> bool {
    let joins = |c: Option<char>, own: Option<char>| {
        c.is_some_and(char::is_alphanumeric) && own.is_some_and(char::is_alphanumeric)
    };
    words.is_empty()
        || text.match_indices(words).any(|(at, _)| {
            let (before, after) = (&text[..at], &text[at + words.len()..]);
            !joins(before.chars().last(), words.chars().next())
                && !joins(after.chars().next(), words.chars().last())
        })
}

impl Node {
    pub fn inside(&self, other: &Node) -> bool {
        self.path.starts_with(&format!("{}/", other.path))
    }

    pub fn ends_with(&self, id: &str) -> bool {
        let path = plain(&self.path);
        path == id || path.ends_with(&format!("/{id}"))
    }

    pub fn is(&self, state: &str) -> Option<bool> {
        self.state[state].as_bool()
    }

    pub fn words(&self) -> String {
        format!("{} {:?} at {}", self.role, self.name, self.path)
    }
}

impl Target {
    pub fn id(id: &str) -> Self {
        Self {
            id: Some(id.to_string()),
            role: None,
            name: None,
            text: None,
            within: Vec::new(),
        }
    }

    /// As a story writes it: `an.id`, or `{id, role, name, text, within}`.
    pub fn parse(value: &Value) -> Result<Self, String> {
        if let Some(id) = value.as_str() {
            return Ok(Self::id(id));
        }
        let map = value
            .as_object()
            .ok_or_else(|| format!("{value} is not a target"))?;
        for key in map.keys() {
            if !["id", "role", "name", "text", "within"].contains(&key.as_str()) {
                return Err(format!("a target has no {key:?}: {value}"));
            }
        }
        let within = match &value["within"] {
            Value::Null => Vec::new(),
            Value::String(one) => vec![one.clone()],
            list => list
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(text_of)
                .collect(),
        };
        Ok(Self {
            id: text_of(&value["id"]),
            role: text_of(&value["role"]),
            name: text_of(&value["name"]),
            text: text_of(&value["text"]),
            within,
        })
    }

    /// Whether something at `path` is this target's, or inside it.
    fn holds(&self, path: &str) -> bool {
        let path = format!("/{}/", plain(path));
        let mut from = 0;
        for id in self.within.iter().chain(&self.id) {
            let Some(at) = path[from..].find(&format!("/{id}/")) else {
                return false;
            };
            from += at + id.len() + 1;
        }
        true
    }

    pub fn words(&self) -> String {
        let mut words = json!({});
        for (key, value) in [
            ("id", &self.id),
            ("role", &self.role),
            ("name", &self.name),
            ("text", &self.text),
        ] {
            if let Some(value) = value {
                words[key] = json!(value);
            }
        }
        if !self.within.is_empty() {
            words["within"] = json!(self.within);
        }
        match (&self.id, words.as_object().map(|map| map.len())) {
            (Some(id), Some(1)) => id.clone(),
            _ => words.to_string(),
        }
    }
}
