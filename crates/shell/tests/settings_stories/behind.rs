// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What holds behind the window: which calls were made and with what, what
//! the window's own settings keep, which page the browser was sent to,
//! which files were written, and that a secret went nowhere else.

use std::path::Path;
use std::sync::atomic::Ordering;

use serde_json::Value;

use crate::engine::READS;
use crate::in_app::Real;
use crate::script::{known, Call};
use crate::steps::Run;
use crate::story::only;

pub const CHECKS: &[&str] = &[
    "engine_calls",
    "call",
    "store",
    "store_lacks",
    "store_writes",
    "opened_url",
    "clipboard",
    "file",
    "no_file",
    "login_item",
    "pressed",
    "relaunched",
    "secret_absent",
];

fn calls(run: &Run) -> Vec<Call> {
    let engine = run.world.engine.iter().flat_map(|e| e.script.calls());
    let account = run.world.account.iter().flat_map(|a| a.script.calls());
    let first_use = run.world.first_use.iter().flat_map(|f| f.script.calls());
    engine.chain(account).chain(first_use).collect()
}

/// The calls that do something, and don't only read.
pub fn acts(run: &Run) -> Vec<Call> {
    let mut calls = calls(run);
    calls.retain(|call| !READS.contains(&call.name.as_str()));
    calls
}

fn named(calls: &[Call]) -> String {
    let names: Vec<&str> = calls.iter().map(|call| call.name.as_str()).collect();
    names.join(", ")
}

/// Whether `value` holds all that `wanted` says.
fn holds(value: &Value, wanted: &Value) -> bool {
    match (value, wanted) {
        (Value::Object(value), Value::Object(wanted)) => wanted
            .iter()
            .all(|(key, wanted)| holds(value.get(key).unwrap_or(&Value::Null), wanted)),
        (value, wanted) => value == wanted,
    }
}

/// Whether `text` holds `wanted`: words, or a list of them.
fn contains(text: &str, wanted: &Value) -> Result<(), String> {
    let list = match wanted {
        Value::Array(list) if !list.is_empty() => list.as_slice(),
        Value::String(one) if !one.is_empty() => std::slice::from_ref(wanted),
        _ => return Err(format!("is asked for no words: `contains` is {wanted}")),
    };
    for one in list {
        let one = one.as_str().ok_or_else(|| format!("{one} is no words"))?;
        if !text.contains(one) {
            return Err(format!("lacks {one:?}: {text:?}"));
        }
    }
    Ok(())
}

/// What holds behind the running app: its settings, in its own file. The
/// rest only a stand-in can say, and is noted as not checked.
fn in_the_app(run: &mut Run, real: &Real, check: &str, with: &Value) -> Result<(), String> {
    match check {
        "store" => real.kept(|kept| keeps(kept, with)),
        "store_lacks" => real.kept(|kept| lacks(kept, with)),
        _ => {
            run.unchecked.push(check.to_string());
            Ok(())
        }
    }
}

fn keeps(kept: &Value, with: &Value) -> Result<(), String> {
    for (field, wanted) in with.as_object().ok_or("store names fields")? {
        let value = &kept[field.as_str()];
        if value != wanted {
            return Err(format!("{field} is {value}, not {wanted}"));
        }
    }
    Ok(())
}

fn lacks(kept: &Value, with: &Value) -> Result<(), String> {
    for field in with.as_array().ok_or("store_lacks lists fields")? {
        let field = field.as_str().ok_or("store_lacks lists fields")?;
        let value = &kept[field];
        if !value.is_null() {
            return Err(format!("{field} is kept as {value}"));
        }
    }
    Ok(())
}

pub fn check(run: &mut Run, check: &str, with: &Value) -> Result<(), String> {
    if let Some(real) = run.world.real.take() {
        let checked = in_the_app(run, &real, check, with);
        run.world.real = Some(real);
        return checked;
    }
    let ok = |met: bool, why: String| met.then_some(()).ok_or(why);
    match check {
        // `none`, or `reads`: only what showing a page asks.
        "engine_calls" => {
            let engine = run.world.engine.iter().flat_map(|e| e.script.calls());
            let made: Vec<Call> = engine.collect();
            let beyond: Vec<Call> = match with.as_str() {
                Some("none") => made,
                Some("reads") => {
                    let acts = |call: &Call| !READS.contains(&call.name.as_str());
                    made.into_iter().filter(acts).collect()
                }
                _ => return Err(format!("no {with}: `none` or `reads`")),
            };
            ok(beyond.is_empty(), format!("it asked {}", named(&beyond)))
        }
        // `{name, with, times | least}`.
        "call" => {
            only(with, "call", &["name", "with", "times", "least"])?;
            let name = with["name"].as_str().ok_or("call has a `name`")?;
            known(name)?;
            let made = calls(run);
            let found: Vec<&Call> = made
                .iter()
                .filter(|call| call.name == name)
                .filter(|call| holds(&call.with, &with["with"]) || with["with"].is_null())
                .collect();
            let n = found.len() as u64;
            let met = match (with["times"].as_u64(), with["least"].as_u64()) {
                (Some(times), _) => n == times,
                (None, least) => n >= least.unwrap_or(1),
            };
            let with_what: Vec<&Value> = made
                .iter()
                .filter(|call| call.name == name)
                .map(|call| &call.with)
                .collect();
            ok(
                met,
                format!("{with} was made {n} times; {name} with {with_what:?}"),
            )
        }
        "store" => keeps(&run.world.store.values(), with),
        "store_lacks" => lacks(&run.world.store.values(), with),
        "store_writes" => {
            let wanted = with.as_u64().ok_or("store_writes is a number")?;
            let writes = run.world.store.writes() as u64;
            ok(writes == wanted, format!("written {writes} times"))
        }
        "opened_url" => {
            let opened = run.world.host.opened_url()?;
            ok(
                opened.as_deref() == with.as_str(),
                format!("it is {opened:?}"),
            )
        }
        "clipboard" => {
            let held = run.world.clipboard()?;
            contains(&held, &with["contains"]).map_err(|e| format!("it {e}"))
        }
        "file" => {
            only(with, "file", &["name", "contains"])?;
            let name = with["name"].as_str().ok_or("file has a `name`")?;
            let text = std::fs::read_to_string(run.world.capsule.path().join(name))
                .map_err(|e| format!("{name}: {e}"))?;
            contains(&text, &with["contains"]).map_err(|e| format!("{name} {e}"))
        }
        "no_file" => {
            let name = with.as_str().ok_or("no_file names a file")?;
            let there = run.world.capsule.path().join(name).exists();
            ok(!there, format!("{name} was written"))
        }
        "login_item" => {
            let login = run.world.login.as_ref().ok_or("there is no login item")?;
            ok(
                with.as_bool() == Some(login.on()),
                format!("it is {}", login.on()),
            )
        }
        "pressed" | "relaunched" => {
            let count = match check {
                "pressed" => &run.world.pressed,
                _ => &run.world.relaunched,
            };
            let count = count.load(Ordering::Relaxed) as u64;
            ok(with.as_u64() == Some(count), format!("{count} times"))
        }
        "secret_absent" => secret(run, with.as_str().ok_or("secret_absent is the secret")?),
        other => Err(format!("nothing checks {other:?}")),
    }
}

/// `secret` is on show nowhere, and in nothing that was written, the
/// automation port's log included: what the port can read of a field, so
/// can whatever else reads the window. Only a password field is not told.
fn secret(run: &mut Run, secret: &str) -> Result<(), String> {
    fn search(folder: &Path, secret: &str) -> Option<String> {
        for entry in std::fs::read_dir(folder).ok()?.flatten() {
            let path = entry.path();
            let found = if path.is_dir() {
                search(&path, secret)
            } else {
                let text = std::fs::read(&path).unwrap_or_default();
                let held = String::from_utf8_lossy(&text).contains(secret);
                let name = path.file_name().unwrap_or_default();
                held.then(|| name.to_string_lossy().into_owned())
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    let tree = run.world.tree()?;
    let shown = tree.texts.iter().map(|text| text.text.clone());
    let painted = tree.painted.iter().flatten().map(|run| run.text.clone());
    let shown = shown.chain(painted);
    let said = tree.nodes.iter().flat_map(|node| {
        let said = [&node.name, &node.value, &node.description];
        said.into_iter().flatten().cloned().collect::<Vec<_>>()
    });
    if let Some(shown) = shown.chain(said).find(|text| text.contains(secret)) {
        return Err(format!("the window shows {shown:?}"));
    }
    if run.world.store.values().to_string().contains(secret) {
        return Err("the window's settings keep it".into());
    }
    let url = run
        .world
        .host
        .opened_url()
        .ok()
        .flatten()
        .unwrap_or_default();
    if url.contains(secret) {
        return Err("the browser was sent it".into());
    }
    match search(run.world.capsule.path(), secret) {
        Some(file) => Err(format!("{file} holds it")),
        None => Ok(()),
    }
}
