// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! First use in the running app, over its own engine: from the first screen
//! to Chat, staying local, then quitting and starting again. It takes the
//! check build, so it runs where `ISONOMIC_APP` names one.

#[allow(dead_code)]
#[path = "settings_stories/own_engine.rs"]
mod own_engine;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use app_driver::{App, Home};
use own_engine::OwnEngine;
use serde_json::{json, Value};

/// How long a step may take to give way to the next.
const COMES_IN: Duration = Duration::from_secs(60);
/// A press while a step still slides in is not taken: press again after this.
const AGAIN_IN: Duration = Duration::from_secs(5);
const LOOK_AGAIN: Duration = Duration::from_millis(200);

/// Each step, and what is pressed there to go on. Steps that have slid away
/// are still in the tree, with buttons of the same names.
const STEPS: [(&str, &str); 7] = [
    ("onboarding", "onboarding-new-account"),
    ("onboarding-terms", "onboarding-accept"),
    ("onboarding-sign-in", "onboarding-local"),
    ("onboarding-created", "onboarding-next"),
    ("onboarding-models", "onboarding-next"),
    ("onboarding-links", "onboarding-next"),
    ("onboarding-finish", "onboarding-next"),
];

/// The first element in the tree that `is` holds of.
fn first<'a>(nodes: &'a Value, is: &dyn Fn(&Value) -> bool) -> Option<&'a Value> {
    nodes.as_array()?.iter().find_map(|node| match is(node) {
        true => Some(node),
        false => first(&node["children"], is),
    })
}

/// Whether an element in sight has `id`.
fn shows(app: &mut App, id: &str) -> Result<bool, String> {
    let tree = app.call(&json!({"call": "tree"}))?;
    let is = |node: &Value| node["id"] == id && node["state"]["visible"] == true;
    Ok(first(&tree["nodes"], &is).is_some())
}

fn until(what: &str, mut holds: impl FnMut() -> Result<bool, String>) -> Result<(), String> {
    let asked = Instant::now();
    while !holds()? {
        if asked.elapsed() > COMES_IN {
            return Err(format!("{what} did not come in {} s", COMES_IN.as_secs()));
        }
        std::thread::sleep(LOOK_AGAIN);
    }
    Ok(())
}

fn press(app: &mut App, (step, id): (&str, &str)) -> Result<(), String> {
    let target = json!({"id": id, "within": [step]});
    app.call(&json!({"call": "act", "action": "click", "target": target}))
        .map(drop)
}

/// Turn off every model that is on, so the test downloads nothing.
fn no_models(app: &mut App) -> Result<(), String> {
    let switch = |node: &Value| node["role"] == "Switch";
    let on = |node: &Value| switch(node) && node["state"]["checked"] == true;
    // The list comes after the step does, with some of them on.
    until("the list of models", || {
        let tree = app.call(&json!({"call": "tree"}))?;
        Ok(first(&tree["nodes"], &switch).is_some())
    })?;
    for _ in 0..20 {
        let tree = app.call(&json!({"call": "tree"}))?;
        let Some(switch) = first(&tree["nodes"], &on) else {
            return Ok(());
        };
        let target = json!({"path": switch["path"]});
        app.call(&json!({"call": "act", "action": "click", "target": target}))?;
        std::thread::sleep(LOOK_AGAIN);
    }
    Err("a model stays on".into())
}

/// Wait for the main window's button called `name`.
fn button(app: &mut App, name: &str) -> Result<(), String> {
    until(name, || {
        let tree = app.call(&json!({"call": "tree"}))?;
        let is = |node: &Value| node["role"] == "Button" && node["name"] == name;
        Ok(first(&tree["nodes"], &is).is_some())
    })
}

fn quit(app: App, engine: &OwnEngine) -> Result<(), String> {
    let status = app.quit()?;
    engine.ends()?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("the app ended with {status}"))
}

#[test]
#[ignore = "takes the check build ISONOMIC_APP names"]
fn a_new_person_gets_to_chat_and_is_known_the_next_time() {
    let program = PathBuf::from(std::env::var("ISONOMIC_APP").expect("ISONOMIC_APP names the app"));
    let home = Home::new().and_then(Home::not_set_up).expect("a Capsule");
    let engine = OwnEngine::of(&home.capsule()).expect("its engine");
    let walk = || -> Result<(), String> {
        let mut app = App::start(&program, &home)?;
        engine.answers()?;
        let started = Instant::now();
        // The screens are drawn for this size, and a hosted Mac's screen is
        // smaller: its window would open cut off, the buttons out of reach.
        app.call(&json!({"call": "window", "size": [1280, 800]}))?;
        let window = app.call(&json!({"call": "window"}))?;
        println!("the window is {}", window["content"]);
        until("the first screen", || shows(&mut app, STEPS[0].1))?;
        for pair in STEPS.windows(2) {
            let (here, (then, _)) = (pair[0], pair[1]);
            if here.0 == "onboarding-models" {
                no_models(&mut app)?;
            }
            let mut last: Option<Instant> = None;
            let mut refused = None;
            let came = until(then, || {
                // Refused while the button is still on its way in.
                let due = last.is_none_or(|at| at.elapsed() > AGAIN_IN);
                if due {
                    refused = press(&mut app, here).err();
                    last = refused.is_none().then(Instant::now);
                }
                shows(&mut app, then)
            });
            came.map_err(|why| format!("{why}; the last press: {refused:?}"))?;
            println!("{then} after {:.1} s", started.elapsed().as_secs_f64());
        }
        std::thread::sleep(AGAIN_IN);
        press(&mut app, STEPS[STEPS.len() - 1])?;
        app.next_window()?;
        println!("the window after {:.1} s", started.elapsed().as_secs_f64());
        // Only Chat has it.
        button(&mut app, "Send")?;
        println!("Chat after {:.1} s", started.elapsed().as_secs_f64());
        quit(app, &engine)?;

        let mut app = App::start(&program, &home)?;
        if shows(&mut app, "onboarding")? {
            return Err("first use came again".into());
        }
        engine.answers()?;
        button(&mut app, "Settings")?;
        println!("again after {:.1} s", started.elapsed().as_secs_f64());
        quit(app, &engine)
    };
    if let Err(why) = walk() {
        let output = std::fs::read_to_string(home.output()).unwrap_or_default();
        // Where the stories keep theirs.
        let logs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/settings-stories");
        if let Err(e) = home.keep_logs(&logs.join("first-use")) {
            println!("its logs could not be kept: {e}");
        }
        panic!("{why}\n{output}");
    }
}
