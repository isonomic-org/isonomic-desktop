// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Steps no person takes on purpose: every button of a page pressed twice
//! at once, each in a window of its own, and more text pasted than anyone
//! writes.

use std::time::Duration;

use serde_json::{json, Value};
use ui::ClipboardItem;

use crate::behind::acts;
use crate::script::Call;
use crate::steps::Run;
use crate::story::{only, read, root};
use crate::tree::Target;
use crate::world::World;

/// How long the window has to come to rest after a press.
const RESTS_IN: Duration = Duration::from_secs(5);

/// `{on: [routes], in: id, but: [ids]}`: press each button of each page
/// twice as fast as the system can, in a window opened for it alone. The
/// window has to answer after it, and nothing may be asked of the engine or
/// the account twice in the same words. `but` names buttons made to be
/// pressed again and again, such as a stepper's.
pub fn double_every(run: &mut Run, with: &Value) -> Result<(), String> {
    only(with, "double_every", &["on", "in", "but"])?;
    let routes = with["on"].as_array().ok_or("double_every lists `on`")?;
    let within = with["in"].as_str().ok_or("double_every has an `in`")?;
    let but: Vec<&str> = with["but"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut wrong = Vec::new();
    for route in routes {
        let route = route.as_str().ok_or("`on` lists routes")?;
        fresh(run, route)?;
        let tree = run.world.tree()?;
        let buttons = tree.nodes(&Target::id(within)).into_iter().filter(|node| {
            let works = node.is("visible") == Some(true) && node.is("disabled") != Some(true);
            node.role == "Button" && works && !but.iter().any(|id| node.path.contains(id))
        });
        let buttons: Vec<String> = buttons.map(|node| node.path.clone()).collect();
        if buttons.is_empty() {
            return Err(format!("{route} has no button to press"));
        }
        for path in buttons {
            if let Err(why) = double_one(run, route, &path) {
                let id = path.rsplit('/').next().unwrap_or(&path);
                wrong.push(format!("{route}, {id}: {why}"));
            }
        }
    }
    wrong
        .is_empty()
        .then_some(())
        .ok_or_else(|| format!("{}: {}", wrong.len(), wrong.join("; ")))
}

fn fresh(run: &mut Run, route: &str) -> Result<(), String> {
    run.world = World::new(run.world.fixture.clone(), false)?;
    run.world.go(route, None)?;
    run.world.idle(RESTS_IN).map(drop)
}

fn double_one(run: &mut Run, route: &str, path: &str) -> Result<(), String> {
    fresh(run, route)?;
    let before = acts(run).len();
    let double = json!({"call": "act", "action": "double", "target": {"path": path}});
    run.world.call(double)?;
    run.world.idle(RESTS_IN)?;
    run.world.look()?;
    let made = acts(run).split_off(before);
    let same = |a: &Call, b: &Call| a.name == b.name && a.with == b.with;
    let twice = |n: &usize| made[..*n].iter().any(|one| same(one, &made[*n]));
    match (0..made.len()).find(twice) {
        Some(n) => Err(format!("{} was asked twice", made[n].name)),
        None => Ok(()),
    }
}

/// `{text, times}`: put the text on the clipboard, that many times over,
/// and paste it where the focus is.
pub fn paste(run: &mut Run, with: &Value) -> Result<(), String> {
    only(with, "paste", &["text", "times"])?;
    let text = with["text"].as_str().ok_or("paste has a `text`")?;
    let times = with["times"].as_u64().unwrap_or(1) as usize;
    let text = text.repeat(times);
    let item = ClipboardItem::new_string(text);
    run.world.here()?.update(|cx| cx.write_to_clipboard(item));
    run.world.press(&["cmd-v"])
}

/// Whether `id` is what `wanted` says, where `*` is any words.
fn fits(wanted: &str, id: &str) -> bool {
    match wanted.split_once('*') {
        None => wanted == id,
        Some((start, rest)) => id.strip_prefix(start).is_some_and(|left| {
            let mut ends = left.char_indices().map(|(at, _)| at).chain([left.len()]);
            ends.any(|at| fits(rest, &left[at..]))
        }),
    }
}

#[test]
fn every_way_to_break_it_is_tried_or_says_why_not() {
    let rows = read(&root().join("break-it.yaml")).expect("break-it.yaml");
    let rows = rows.as_object().expect("a map of rows");
    let stories = crate::stories();
    let runs: Vec<&str> = stories
        .iter()
        .filter(|story| story.blocked.is_none())
        .map(|story| story.id.as_str())
        .collect();
    let mut wrong = Vec::new();
    for (row, says) in rows {
        let named = says["stories"].as_array();
        let named = named.into_iter().flatten().filter_map(Value::as_str);
        let gone = named.filter(|wanted| !runs.iter().any(|id| fits(wanted, id)));
        wrong.extend(gone.map(|wanted| format!("{row}: no story that runs is {wanted}")));
        if ["stories", "also", "not_here"]
            .iter()
            .all(|key| says[key].is_null())
        {
            wrong.push(format!("{row}: nothing tries it"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
