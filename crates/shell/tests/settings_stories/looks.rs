// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checks of everything on show at once: that every control says its name,
//! that nothing lies over something else or outside the window, that the
//! keyboard reaches every control in reading order and gets out again.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::in_view::in_view;
use crate::paint::Run;
use crate::steps;
use crate::story::only;
use crate::tree::{Node, Target, Tree, CONTROLS};

/// What needs a real picture, which this layer does not have.
const PAINTED: &[&str] = &["focus_ring_visible", "matches_design"];

/// What is read from the frames of a window run here.
const READ_BACK: &[&str] = &["contrast", "no_cut_text", "still", "moves"];

fn painted<'a>(tree: &'a Tree, within: &Target) -> Result<Vec<&'a Run>, String> {
    if tree.painted.is_none() {
        return Err("this story runs where frames are not read".into());
    }
    let found = tree.painted(within);
    match found.is_empty() {
        true => Err(format!("{} shows no words", within.words())),
        false => Ok(found),
    }
}

fn listed(wrong: Vec<String>) -> Result<(), String> {
    match wrong.len() {
        0 => Ok(()),
        n => Err(format!("{n}: {}", wrong[..n.min(6)].join("; "))),
    }
}

/// The controls in `within`. A check of none would hold of anything.
fn controls<'a>(tree: &'a Tree, within: &Target) -> Result<Vec<&'a Node>, String> {
    let nodes = tree.nodes(within).into_iter();
    let found: Vec<&Node> = nodes
        .filter(|node| CONTROLS.contains(&node.role.as_str()))
        .collect();
    match found.is_empty() {
        true => Err(format!("{} holds no control", within.words())),
        false => Ok(found),
    }
}

/// Everything in `within`, which has to be there.
fn shown<'a>(tree: &'a Tree, within: &Target) -> Result<Vec<&'a Node>, String> {
    match tree.present(within) {
        true => Ok(tree.nodes(within)),
        false => Err(format!("{} is not on show", within.words())),
    }
}

/// `with` as the part of the window to look in: a target, or all of it.
fn part(with: &Value) -> Result<Target, String> {
    match with {
        Value::Bool(_) | Value::Null => Target::parse(&json!({})),
        target => Target::parse(target),
    }
}

pub fn check(run: &mut steps::Run, tree: &Tree, check: &str, with: &Value) -> Result<(), String> {
    // The port tells of the running app's elements, not of what it painted.
    let unread = run.world.real.is_some() && READ_BACK.contains(&check);
    if PAINTED.contains(&check) || unread {
        run.unchecked.push(check.to_string());
        return Ok(());
    }
    let within = part(with);
    match check {
        "all_named" => {
            let nameless = |node: &&Node| node.name.as_deref().unwrap_or("").trim().is_empty();
            let found = controls(tree, &within?)?;
            listed(
                found
                    .into_iter()
                    .filter(nameless)
                    .map(Node::words)
                    .collect(),
            )
        }
        // Two controls of one name in one row can't be told apart by ear.
        "names_differ" => {
            let mut seen: BTreeMap<(String, &str, &str), usize> = BTreeMap::new();
            for node in controls(tree, &within?)? {
                let row = node.path.rsplit_once("/item-").map(|(group, rest)| {
                    format!(
                        "{group}/item-{}",
                        rest.split('/').next().unwrap_or_default()
                    )
                });
                if let (Some(row), Some(name)) = (row, &node.name) {
                    *seen.entry((row, &node.role, name)).or_default() += 1;
                }
            }
            let twice = seen.into_iter().filter(|(_, n)| *n > 1);
            listed(twice.map(|(key, n)| format!("{n} of {key:?}")).collect())
        }
        // Nor can two of one name anywhere in a list of things to choose.
        // What has no name at all is for `all_named`.
        "names_unique" => {
            let mut seen: BTreeMap<(&str, &str), usize> = BTreeMap::new();
            for node in controls(tree, &within?)? {
                if let Some(name) = node.name.as_deref().filter(|name| !name.is_empty()) {
                    *seen.entry((&node.role, name)).or_default() += 1;
                }
            }
            let twice = seen.into_iter().filter(|(_, n)| *n > 1);
            let twice = twice.map(|((role, name), n)| format!("{n} of {role} {name:?}"));
            listed(twice.collect())
        }
        "values_said" => {
            let silent = |node: &&Node| match node.role.as_str() {
                "Switch" | "CheckBox" | "RadioButton" => node.is("checked").is_none(),
                "Tab" => node.is("selected").is_none(),
                "TextInput" | "MultilineTextInput" => node.value.is_none(),
                _ => false,
            };
            let found = controls(tree, &within?)?;
            listed(found.into_iter().filter(silent).map(Node::words).collect())
        }
        "drawn" => {
            let empty = |node: &&Node| node.bounds[2] < 1. || node.bounds[3] < 1.;
            let within = within?;
            let found = shown(tree, &within)?;
            if found.is_empty() {
                return Err(format!("{} is words, not a part", within.words()));
            }
            listed(found.into_iter().filter(empty).map(Node::words).collect())
        }
        "inside_the_window" => {
            let (width, _) = size(run)?;
            let out = |b: &[f64; 4]| b[0] < -0.5 || b[0] + b[2] > width + 0.5;
            let within = within?;
            let nodes = controls(tree, &within)?.into_iter();
            let nodes = nodes.filter(|node| out(&node.bounds)).map(Node::words);
            let texts = tree.texts(&within).into_iter();
            let texts = texts.filter(|text| text.visible && out(&text.bounds));
            listed(
                nodes
                    .chain(texts.map(|text| format!("{:?}", text.text)))
                    .collect(),
            )
        }
        // The thing itself and every control in it, top and bottom too: for
        // what does not scroll, such as a dialog.
        "whole_in_window" => {
            let (width, height) = size(run)?;
            let out = |b: &[f64; 4]| {
                let beside = b[0] < -0.5 || b[0] + b[2] > width + 0.5;
                beside || b[1] < -0.5 || b[1] + b[3] > height + 0.5
            };
            let within = within?;
            controls(tree, &within)?;
            let nodes = tree.nodes(&within).into_iter();
            let nodes = nodes.filter(|node| node.is("visible") != Some(true) || out(&node.bounds));
            listed(nodes.map(Node::words).collect())
        }
        // Text cut off at the side of what it is drawn in. A line that ends
        // in an ellipsis is cut on purpose.
        "no_cut_text" => {
            let runs = painted(tree, &within?)?.into_iter();
            // Navigation labels must stay readable even when the widget
            // deliberately elides them. The search hint is not a label.
            let sidebar = with.as_str() == Some("settings-sidebar");
            let cut = runs.filter(|run| {
                if sidebar {
                    run.cut || (run.text.ends_with('…') && run.text != "Search…")
                } else {
                    run.cut && !run.text.contains('…')
                }
            });
            listed(cut.map(|run| format!("{:?}", run.text)).collect())
        }
        // Every word stands out 4.5 to 1 from what is behind it, or 3 to 1
        // when it is large. What is switched off is let off, as the rule
        // has it.
        "contrast" => {
            let within = within?;
            let level = |b: &[f64; 4], y: f64| b[1] - 12. <= y && y <= b[1] + b[3] + 28.;
            // A row that is off is pale as a whole; a control that is off
            // beside one that works is pale by itself.
            let works = |node: &&Node| {
                CONTROLS.contains(&node.role.as_str()) && node.is("disabled") != Some(true)
            };
            let working: Vec<f64> = tree
                .nodes
                .iter()
                .filter(works)
                .map(|n| n.bounds[1])
                .collect();
            let (rows, alone): (Vec<&Node>, Vec<&Node>) = tree
                .nodes
                .iter()
                .filter(|node| {
                    let row = node.path.ends_with(".why") && node.role.is_empty();
                    row || node.is("disabled") == Some(true)
                })
                .partition(|node| {
                    node.role.is_empty() || !working.iter().any(|y| level(&node.bounds, *y))
                });
            // The hint in an empty field is pale by the library's design.
            let hints = |node: &&Node| {
                let field = node.role.ends_with("TextInput");
                field && node.value.as_deref().unwrap_or_default().is_empty()
            };
            let hints: Vec<[f64; 4]> = tree.nodes.iter().filter(hints).map(|n| n.bounds).collect();
            let let_off = |run: &Run| {
                let middle = run.bounds[1] + run.bounds[3] / 2.;
                let left = run.bounds[0];
                let hint = |b: &[f64; 4]| {
                    let level = b[1] <= middle && middle <= b[1] + b[3];
                    level && b[0] - 1. <= left && left <= b[0] + b[2]
                };
                if hints.iter().any(hint) {
                    return true;
                }
                let own = |b: &[f64; 4]| {
                    let level = b[1] <= middle && middle <= b[1] + b[3];
                    level && b[0] <= left && left <= b[0] + b[2]
                };
                rows.iter().any(|node| level(&node.bounds, middle))
                    || alone.iter().any(|node| own(&node.bounds))
            };
            let weak = painted(tree, &within)?
                .into_iter()
                .filter(|run| !let_off(run))
                .filter(|run| {
                    let least = if run.size >= 24. { 3. } else { 4.5 };
                    run.contrast.is_some_and(|contrast| contrast < least)
                })
                .map(|run| format!("{:?} at {:.1}", run.text, run.contrast.unwrap_or_default()));
            let weak = weak.collect();
            if !hints.is_empty() {
                run.unchecked.push("contrast of field hints".into());
            }
            listed(weak)
        }
        // Every row that is off says so in words.
        "off_rows_say_why" => {
            let rows = shown(tree, &within?)?.into_iter();
            let silent = rows
                .filter(|node| node.path.ends_with(".why"))
                .filter(|node| {
                    let id = node.path.rsplit('/').next().unwrap_or_default();
                    tree.said(&Target::id(id)).is_empty()
                });
            listed(silent.map(|node| node.path.clone()).collect())
        }
        // Whether the next frames draw just what this one does.
        "still" | "moves" => {
            let first = run.world.look()?;
            let mut moved = false;
            for _ in 0..6 {
                run.world.pass(std::time::Duration::from_millis(30));
                moved |= run.world.look()? != first;
            }
            match (moved, check) {
                (true, "still") => Err("the window moves by itself".into()),
                (false, "moves") => Err("nothing in the window moves".into()),
                _ => Ok(()),
            }
        }
        "theme" => {
            let window = run.world.call(json!({"call": "window"}))?;
            (window["theme"] == *with)
                .then_some(())
                .ok_or_else(|| format!("it is {}", window["theme"]))
        }
        "no_overlap" => {
            let found = controls(tree, &within?)?;
            let shown: Vec<&Node> = found
                .into_iter()
                .filter(|node| node.is("visible") == Some(true))
                .collect();
            let mut wrong = Vec::new();
            for (n, a) in shown.iter().enumerate() {
                for b in &shown[n + 1..] {
                    let nested = a.inside(b) || b.inside(a);
                    if !nested && over(&in_view(tree, a), &in_view(tree, b)) {
                        wrong.push(format!("{} and {}", a.words(), b.words()));
                    }
                }
            }
            listed(wrong)
        }
        "no_spinner" => {
            let turning = |node: &&Node| {
                let busy = ["Spinner", "ProgressIndicator"].contains(&node.role.as_str());
                busy || node.path.ends_with(".loading")
            };
            let found = shown(tree, &within?)?.into_iter();
            listed(found.filter(turning).map(Node::words).collect())
        }
        "lacks_words" => {
            let mut wrong = Vec::new();
            let words = with.as_array().filter(|words| !words.is_empty());
            if run.world.real.is_some() {
                // The port tells only the words some components say they draw.
                run.unchecked.push(check.to_string());
            }
            for word in words.ok_or("lacks_words lists words")? {
                let word = word.as_str().ok_or("lacks_words lists words")?;
                let sought = word.to_lowercase();
                let holds = |text: &str| {
                    let text = text.to_lowercase();
                    let mut words = text.split(|c: char| !c.is_alphanumeric());
                    match sought.contains(' ') {
                        true => text.contains(&sought),
                        false => words.any(|one| one == sought),
                    }
                };
                let shown = tree.texts.iter().map(|text| &text.text);
                let said = tree.nodes.iter().filter_map(|node| node.name.as_ref());
                wrong.extend(
                    shown
                        .chain(said)
                        .filter(|text| holds(text))
                        .map(|text| format!("{word:?} in {text:?}")),
                );
            }
            listed(wrong)
        }
        other => Err(format!("nothing checks {other:?}")),
    }
}

fn over(a: &[f64; 4], b: &[f64; 4]) -> bool {
    // Edges that touch, or share a border's pixel, are side by side.
    let apart = 1.5;
    a[0] + a[2] > b[0] + apart
        && b[0] + b[2] > a[0] + apart
        && a[1] + a[3] > b[1] + apart
        && b[1] + b[3] > a[1] + apart
}

/// How large the window is inside.
pub fn size(run: &mut steps::Run) -> Result<(f64, f64), String> {
    let window = run.world.call(json!({"call": "window"}))?;
    let content = &window["content"];
    Ok((
        content["w"].as_f64().unwrap_or_default(),
        content["h"].as_f64().unwrap_or_default(),
    ))
}

/// Press Tab from the search field, the first stop in Settings, or from
/// `from`, until the focus comes round again:
/// every control inside `with` that can be worked is reached once, from
/// top to bottom, and the focus is never stuck.
pub fn tab_through(run: &mut steps::Run, with: &Value) -> Result<(), String> {
    let from = &with["from"];
    let within = match from {
        Value::Null => Target::parse(with)?,
        _ => {
            only(with, "tab_through", &["in", "from"])?;
            Target::parse(&with["in"])?
        }
    };
    let mut reached: Vec<Node> = Vec::new();
    let (first, take) = match from {
        Value::Null => (json!({"role": "TextInput", "name": "Search..."}), "click"),
        from => (from.clone(), "focus"),
    };
    let first = Target::parse(&first)?;
    let first = run.world.tree()?.control(&first)?.path.clone();
    run.world
        .call(json!({"call": "act", "action": take, "target": {"path": first.clone()}}))?;
    let mut last: Option<String> = None;
    let mut round = false;
    // Stops where nothing said it has the focus.
    let mut silent = 0;
    for _ in 0..400 {
        run.world.press(&["tab"])?;
        let tree = run.world.tree()?;
        let focused = tree
            .nodes
            .iter()
            .rfind(|node| node.is("focused") == Some(true));
        let path = focused.map(|node| node.path.clone());
        if path.is_some() && path == last {
            return Err(format!("Tab stays on {}", path.unwrap_or_default()));
        }
        if let Some(node) = focused {
            if reached.iter().any(|seen| seen.path == node.path) {
                round = true;
                break;
            }
            // Of a window whose steps lie over one another, only the one on
            // top is worked.
            if !from.is_null() && !tree.nodes(&within).iter().any(|own| own.path == node.path) {
                return Err(format!("Tab leaves it for {}", node.words()));
            }
            reached.push(node.clone());
        } else {
            silent += 1;
        }
        last = path;
    }
    if !round {
        return Err("Tab never comes round again".into());
    }
    let tree = run.world.tree()?;
    let missed = controls(&tree, &within)?
        .into_iter()
        .filter(|node| node.is("disabled") != Some(true))
        // Of a row of tabs only the one selected is a stop: the arrow keys
        // go on from it.
        .filter(|node| node.role != "Tab" || node.is("selected") == Some(true))
        .filter(|node| {
            let own = format!("{}/", node.path);
            let around = |seen: &Node| node.path.starts_with(&format!("{}/", seen.path));
            !reached
                .iter()
                .any(|seen| seen.path == node.path || seen.path.starts_with(&own) || around(seen))
        })
        .collect::<Vec<_>>();
    // The library's link rows are stops that do not say whether they have
    // the focus: each needs a stop of its own where nothing else did.
    let (links, mut missed): (Vec<&Node>, Vec<&Node>) = missed
        .into_iter()
        .partition(|node| node.role == "Link" && node.is("focused").is_none());
    if links.len() > silent {
        missed.extend(links);
    }
    let missed = missed.into_iter().map(Node::words).collect();
    listed(missed).map_err(|e| format!("Tab does not reach {e}"))?;
    let inside: Vec<&Node> = reached
        .iter()
        .filter(|node| node.path != first)
        .filter(|node| tree.nodes(&within).iter().any(|own| own.path == node.path))
        .collect();
    for pair in inside.windows(2) {
        // A row's controls may differ a little in height; the top of the
        // next column is not a step back.
        let [last, next] = [&pair[0].bounds, &pair[1].bounds];
        let right = next[0] >= last[0] + last[2];
        if next[1] + next[3] < last[1] && !right {
            return Err(format!(
                "Tab goes up from {} to {}",
                pair[0].words(),
                pair[1].words()
            ));
        }
    }
    run.unchecked.push("focus_ring_visible".into());
    Ok(())
}
