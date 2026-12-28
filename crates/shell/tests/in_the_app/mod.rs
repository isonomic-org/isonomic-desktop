// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the tests that walk through the running app share.
#![allow(dead_code)]

#[path = "../settings_stories/own_engine.rs"]
pub mod own_engine;

use std::path::Path;
use std::time::{Duration, Instant};

use app_driver::{App, Home};
use own_engine::OwnEngine;
use serde_json::{json, Value};

/// How long a step may take to give way to the next.
pub const COMES_IN: Duration = Duration::from_secs(60);
/// A press while a step still slides in is not taken: press again after this.
pub const AGAIN_IN: Duration = Duration::from_secs(5);
pub const LOOK_AGAIN: Duration = Duration::from_millis(200);

/// The first element in the tree that `is` holds of.
pub fn first<'a>(nodes: &'a Value, is: &dyn Fn(&Value) -> bool) -> Option<&'a Value> {
    nodes.as_array()?.iter().find_map(|node| match is(node) {
        true => Some(node),
        false => first(&node["children"], is),
    })
}

/// Whether an element in sight has `id`.
pub fn shows(app: &mut App, id: &str) -> Result<bool, String> {
    let tree = app.call(&json!({"call": "tree"}))?;
    let is = |node: &Value| node["id"] == id && node["state"]["visible"] == true;
    Ok(first(&tree["nodes"], &is).is_some())
}

pub fn until(what: &str, mut holds: impl FnMut() -> Result<bool, String>) -> Result<(), String> {
    let asked = Instant::now();
    while !holds()? {
        if asked.elapsed() > COMES_IN {
            return Err(format!("{what} did not come in {} s", COMES_IN.as_secs()));
        }
        std::thread::sleep(LOOK_AGAIN);
    }
    Ok(())
}

pub fn press(app: &mut App, (step, id): (&str, &str)) -> Result<(), String> {
    let target = json!({"id": id, "within": [step]});
    app.call(&json!({"call": "act", "action": "click", "target": target}))
        .map(drop)
}

/// How far one turn of the wheel moves a list, in pixels.
const TURN: f64 = 240.;

/// Turn off every model that is on, so the test downloads nothing.
pub fn no_models(app: &mut App) -> Result<(), String> {
    let switch = |node: &Value| node["role"] == "Switch";
    let on = |node: &Value| switch(node) && node["state"]["checked"] == true;
    // The list comes after the step does, with some of them on.
    until("the list of models", || {
        let tree = app.call(&json!({"call": "tree"}))?;
        Ok(first(&tree["nodes"], &switch).is_some())
    })?;
    let shown = |node: &Value| node["state"]["visible"] != false;
    let mut last = Value::Null;
    for _ in 0..40 {
        let tree = app.call(&json!({"call": "tree"}))?;
        if first(&tree["nodes"], &on).is_none() {
            return Ok(());
        }
        // One that is on and in view is pressed; else the list is turned,
        // under one of its switches in view, toward one that is on.
        let request = match first(&tree["nodes"], &|node| on(node) && shown(node)) {
            Some(node) => {
                json!({"call": "act", "action": "click", "target": {"path": node["path"]}})
            }
            None => {
                let away = first(&tree["nodes"], &on).ok_or("no model is on")?;
                let near = first(&tree["nodes"], &|node| switch(node) && shown(node));
                let near = near.ok_or("no model is in view")?;
                let toward = |axis: &str| {
                    let at = |node: &Value| node["bounds"][axis].as_f64().unwrap_or_default();
                    match at(away).total_cmp(&at(near)) {
                        std::cmp::Ordering::Greater => -TURN,
                        std::cmp::Ordering::Less => TURN,
                        std::cmp::Ordering::Equal => 0.,
                    }
                };
                json!({
                    "call": "act", "action": "scroll", "target": {"path": near["path"]},
                    "delta": [toward("x"), toward("y")],
                })
            }
        };
        app.call(&request)?;
        last = request;
        std::thread::sleep(LOOK_AGAIN);
    }
    Err(format!("a model stays on; the last try was {last}"))
}

/// Wait for the main window's button called `name`.
pub fn button(app: &mut App, name: &str) -> Result<(), String> {
    until(name, || {
        let tree = app.call(&json!({"call": "tree"}))?;
        let is = |node: &Value| node["role"] == "Button" && node["name"] == name;
        Ok(first(&tree["nodes"], &is).is_some())
    })
}

pub fn quit(app: App, engine: &OwnEngine) -> Result<(), String> {
    ended(app.quit()?, engine)
}

/// Quit as the system does it, where a test can have it do so.
pub fn quit_by_system(app: App, engine: &OwnEngine) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let status = app.quit_by_system()?;
    #[cfg(not(target_os = "macos"))]
    let status = app.quit()?;
    ended(status, engine)
}

fn ended(status: std::process::ExitStatus, engine: &OwnEngine) -> Result<(), String> {
    engine.ends()?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("the app ended with {status}"))
}

/// Press `here` until the step `then` is there.
pub fn go_on(app: &mut App, here: (&str, &str), then: &str) -> Result<(), String> {
    let mut last: Option<Instant> = None;
    let mut refused = None;
    let came = until(then, || {
        // Refused while the button is still on its way in.
        let due = last.is_none_or(|at| at.elapsed() > AGAIN_IN);
        if due {
            refused = press(app, here).err();
            last = refused.is_none().then(Instant::now);
        }
        shows(app, then)
    });
    came.map_err(|why| format!("{why}; the last press: {refused:?}"))
}

/// Say `why` a walk failed, with what the app wrote, and keep its logs
/// where the stories keep theirs, in `name`.
pub fn failed(home: &Home, name: &str, why: &str) -> ! {
    let output = std::fs::read_to_string(home.output()).unwrap_or_default();
    let logs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/settings-stories");
    if let Err(e) = home.keep_logs(&logs.join(name)) {
        println!("its logs could not be kept: {e}");
    }
    panic!("{why}\n{output}");
}
