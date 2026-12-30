// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a story expects to find: on show, read from the window's element
//! tree, or behind the window, read from the stand-ins ([`crate::behind`]).

use serde_json::{json, Value};

use crate::steps::Run;
use crate::story::only;
use crate::tree::{Node, Target, Tree, CONTROLS};
use crate::{behind, looks};

/// Every expectation in `with`: a map of checks, or a list of such maps.
pub fn all(run: &mut Run, with: &Value) -> Result<(), String> {
    if let Some(list) = with.as_array() {
        return list.iter().try_for_each(|one| all(run, one));
    }
    let map = with.as_object().ok_or("expect holds checks")?;
    for (check, with) in map {
        one(run, check, with).map_err(|e| format!("{check}: {e}"))?;
    }
    Ok(())
}

fn each(with: &Value) -> Vec<Value> {
    match with {
        // A check of nothing holds of anything: it is not a target either.
        Value::Array(list) if list.is_empty() => vec![Value::Null],
        Value::Array(list) => list.clone(),
        one => vec![one.clone()],
    }
}

/// The checks that take a list and hold of each thing in it alone.
const EACH: &[&str] = &[
    "present",
    "absent",
    "text",
    "named",
    "disabled",
    "enabled",
    "on",
    "off",
    "selected",
    "unselected",
    "expanded",
    "focused",
];

fn one(run: &mut Run, check: &str, with: &Value) -> Result<(), String> {
    if behind::CHECKS.contains(&check) {
        return behind::check(run, check, with);
    }
    // One at a time in the app: what comes into view for the second may
    // take the first out of it.
    if let (Some(_), true, Value::Array(list)) = (&run.world.real, EACH.contains(&check), with) {
        if list.len() > 1 {
            return list.iter().try_for_each(|with| one(run, check, with));
        }
    }
    // Everything the check names is looked for where it stands on the page.
    let mut tree = run.world.tree()?;
    if run.world.real.is_some() {
        for with in each(with) {
            let named = with.get("target").unwrap_or(&with);
            if let Ok(target) = Target::parse(named) {
                tree = run.world.tree_with(&target)?;
            }
        }
    }
    match check {
        // The window answered, so it is there.
        "alive" => Ok(()),
        "present" | "absent" => each(with).iter().try_for_each(|target| {
            let target = Target::parse(target)?;
            if check == "absent" && target.text.is_some() && run.world.real.is_some() {
                run.unchecked
                    .push(format!("that {} is nowhere", target.words()));
            }
            match (tree.present(&target), check) {
                (true, "present") | (false, "absent") => Ok(()),
                (true, _) => Err(format!("{} is on show", target.words())),
                (false, _) => Err(format!("{} is not on show", target.words())),
            }
        }),
        "text" => each(with)
            .iter()
            .try_for_each(|with| text(run, &tree, with)),
        "named" => each(with).iter().try_for_each(|target| {
            let target = Target::parse(target)?;
            let nodes = tree.nodes(&target);
            let node = match tree.control(&target) {
                Ok(node) => node,
                // Not a control: a dialog, a list.
                Err(why) => *nodes.iter().find(|n| !n.role.is_empty()).ok_or(why)?,
            };
            let name = node.name.as_deref().unwrap_or_default().trim();
            let named = !name.is_empty();
            named
                .then_some(())
                .ok_or(format!("{} has no name", node.words()))
        }),
        "role" => {
            let target = Target::parse(&with["target"])?;
            let wanted = with["is"].as_str().ok_or("role says `is`")?;
            let found = tree.nodes(&target);
            let has = found.iter().any(|node| node.role == wanted);
            let roles: Vec<&str> = found.iter().map(|node| node.role.as_str()).collect();
            has.then_some(())
                .ok_or_else(|| format!("{} is {roles:?}, not {wanted}", target.words()))
        }
        "disabled" | "enabled" => each(with).iter().try_for_each(|target| {
            let target = Target::parse(target)?;
            able(&tree, &target, check == "enabled")
        }),
        "on" | "off" => state(&tree, with, "checked", check == "on"),
        "selected" | "expanded" | "focused" => state(&tree, with, check, true),
        "unselected" => state(&tree, with, "selected", false),
        "value" => {
            let target = Target::parse(&with["target"])?;
            let node = tree.control(&target)?;
            let value = shown_value(node);
            let wanted = with["equals"].as_str().ok_or("value says `equals`")?;
            if value.is_empty() && !wanted.is_empty() && run.world.real.is_some() {
                // A field tells its text only while the system's
                // accessibility is on.
                run.unchecked.push(format!("the value {wanted:?}"));
                return Ok(());
            }
            (value == wanted)
                .then_some(())
                .ok_or_else(|| format!("{} says {value:?}, not {wanted:?}", node.words()))
        }
        "changed" => changed(run, &tree, with),
        "count" => {
            let [exact, least] = ["is", "least"].map(|key| with[key].as_u64());
            let wanted = exact.or(least.filter(|least| *least > 0));
            let wanted = wanted.ok_or("count says `is`, or `least` one")? as usize;
            let mut target = with.clone();
            if let Some(target) = target.as_object_mut() {
                target.remove("is");
                target.remove("least");
            }
            let found = match target["starts"].as_str() {
                Some(starts) => {
                    only(with, "count of `starts`", &["starts", "is", "least"])?;
                    rows(&tree, starts).len()
                }
                None => {
                    let target = Target::parse(&target)?;
                    let painted = target
                        .text
                        .as_ref()
                        .map_or(0, |_| tree.painted(&target).len());
                    tree.nodes(&target)
                        .len()
                        .max(tree.texts(&target).len())
                        .max(painted)
                }
            };
            (found == wanted || exact.is_none() && found > wanted)
                .then_some(())
                .ok_or_else(|| format!("{with} finds {found}"))
        }
        "order" => {
            let mut last = f64::MIN;
            for target in each(with) {
                let target = Target::parse(&target)?;
                let top = top(&tree, &target)?;
                if top < last {
                    return Err(format!("{} stands above the one before it", target.words()));
                }
                last = top;
            }
            Ok(())
        }
        "first_use_over" => match run.world.first_use_over()? {
            over if with == &json!(over) => Ok(()),
            true => Err("first use handed over to the main window".into()),
            false => Err("first use has not handed over to the main window".into()),
        },
        "route" => {
            let wanted = with.as_str().ok_or("route is a route")?;
            let route = run.world.route()?;
            (route == wanted)
                .then_some(())
                .ok_or_else(|| format!("the window is at {route}, not {wanted}"))
        }
        _ => looks::check(run, &tree, check, with),
    }
}

/// The words, or the list of them, that `with` has under `key`.
fn words<'a>(with: &'a Value, key: &str) -> Result<Vec<&'a str>, String> {
    let list = match &with[key] {
        Value::Null => return Ok(Vec::new()),
        Value::Array(list) if !list.is_empty() => list.as_slice(),
        one => std::slice::from_ref(one),
    };
    list.iter()
        .map(|one| one.as_str().filter(|one| !one.is_empty()))
        .collect::<Option<_>>()
        .ok_or_else(|| format!("`{key}` is words, or a list of them: {}", with[key]))
}

/// `{target, contains | equals | lacks | not_empty}`.
fn text(run: &mut Run, tree: &Tree, with: &Value) -> Result<(), String> {
    let target = Target::parse(&with["target"])?;
    if !tree.present(&target) {
        return Err(format!("{} is not on show", target.words()));
    }
    let said = tree.said(&target);
    let mut checked = false;
    for wanted in words(with, "contains")? {
        checked = true;
        let capsule;
        let wanted = if wanted == "$CAPSULE" {
            capsule = match &run.world.real {
                Some(real) => real.capsule(),
                None => run.world.capsule.path().to_owned(),
            };
            capsule.to_str().ok_or("Capsule path is not UTF-8")?
        } else {
            wanted
        };
        if !said.contains(wanted) && run.world.real.is_some() {
            // The port tells only the words some components say they draw.
            run.unchecked.push(format!("the words {wanted:?}"));
        } else if !said.contains(wanted) {
            return Err(format!("{} says {said:?}, not {wanted:?}", target.words()));
        }
    }
    for barred in words(with, "lacks")? {
        checked = true;
        if run.world.real.is_some() {
            run.unchecked
                .push(format!("that {barred:?} is said nowhere"));
        }
        if said.contains(barred) {
            return Err(format!("{} says {barred:?}: {said:?}", target.words()));
        }
    }
    if with["not_empty"] == true {
        checked = true;
        if said.trim().is_empty() {
            return Err(format!("{} says nothing", target.words()));
        }
    }
    let known = ["target", "contains", "lacks", "not_empty"];
    let odd = with.as_object().into_iter().flatten();
    if let Some((odd, _)) = odd
        .into_iter()
        .find(|(key, _)| !known.contains(&key.as_str()))
    {
        return Err(format!("text has no {odd:?}"));
    }
    checked
        .then_some(())
        .ok_or("text says what it looks for".into())
}

/// Off means that nothing in `target` can be worked, and that it is
/// something that could be: a control that is off, or a row that says why
/// it is. On means that something can.
fn able(tree: &Tree, target: &Target, wanted: bool) -> Result<(), String> {
    if !tree.present(target) {
        return Err(format!("{} is not on show", target.words()));
    }
    let nodes = tree.nodes(target);
    let mut controls = nodes
        .iter()
        .filter(|node| CONTROLS.contains(&node.role.as_str()));
    let on = controls.find(|node| node.is("disabled") != Some(true));
    match (on, wanted) {
        (Some(_), true) => Ok(()),
        (None, false) => {
            let off = nodes.iter().any(|node| node.is("disabled") == Some(true));
            let says_why = target.id.as_deref().is_some_and(|id| {
                let why = Target::id(&format!("{id}.why"));
                id.ends_with(".why") || tree.present(&why)
            });
            (off || says_why)
                .then_some(())
                .ok_or_else(|| format!("{} is no control and no row that is off", target.words()))
        }
        (Some(node), false) => Err(format!("{} can be worked", node.words())),
        (None, true) => Err(format!("nothing in {} can be worked", target.words())),
    }
}

fn state(tree: &Tree, with: &Value, state: &str, wanted: bool) -> Result<(), String> {
    each(with).iter().try_for_each(|target| {
        let target = Target::parse(target)?;
        let nodes = tree.nodes(&target);
        // The node that has the state at all, the outermost one first.
        let node = nodes
            .iter()
            .find(|node| node.is(state).is_some())
            .ok_or_else(|| format!("nothing in {} can be {state}", target.words()))?;
        let any = state == "focused" && nodes.iter().any(|node| node.is(state) == Some(true));
        (any || node.is(state) == Some(wanted))
            .then_some(())
            .ok_or_else(|| format!("{}: {state} is {:?}", node.words(), node.is(state)))
    })
}

/// What a control shows as its value: its own, or, for a picker that is a
/// button, its name.
pub fn shown_value(node: &Node) -> String {
    match (&node.value, &node.name) {
        (Some(value), _) => value.clone(),
        (None, Some(name)) => name.clone(),
        _ => String::new(),
    }
}

/// `{target, state: value | checked | selected | text}`: not what it was
/// when the page was opened, or when this was last asked.
fn changed(run: &mut Run, tree: &Tree, with: &Value) -> Result<(), String> {
    let target = Target::parse(&with["target"])?;
    let what = with["state"].as_str().ok_or("changed says which `state`")?;
    let read = |tree: &Tree| -> Result<Value, String> {
        Ok(match what {
            "text" => json!(tree.said(&target)),
            "value" => json!(shown_value(tree.control(&target)?)),
            state => json!(tree.control(&target)?.is(state)),
        })
    };
    let was = read(run.before.as_ref().ok_or("nothing was on show before")?)?;
    let now = read(tree)?;
    run.before = Some(tree.clone());
    (was != now)
        .then_some(())
        .ok_or_else(|| format!("{} is still {now}", target.words()))
}

/// The ids on show that start with `starts` and hold no further part.
pub fn rows(tree: &Tree, starts: &str) -> Vec<String> {
    let paths = tree.nodes.iter().map(|node| &node.path);
    let paths = paths.chain(tree.texts.iter().map(|text| &text.path));
    let mut found: Vec<String> = paths
        .flat_map(|path| path.split(['/', '#']))
        .filter(|id| {
            let rest = id.strip_prefix(starts);
            rest.is_some_and(|rest| !rest.is_empty() && !rest.contains('.'))
        })
        .map(str::to_string)
        .collect();
    found.sort();
    found.dedup();
    found
}

fn top(tree: &Tree, target: &Target) -> Result<f64, String> {
    let nodes = tree.nodes(target);
    let texts = tree.texts(target);
    let tops = nodes.iter().map(|node| node.bounds[1]);
    tops.chain(texts.iter().map(|text| text.bounds[1]))
        .reduce(f64::min)
        .ok_or_else(|| format!("{} is not on show", target.words()))
}
