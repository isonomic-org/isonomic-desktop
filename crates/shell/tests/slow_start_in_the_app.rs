// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A start on a busy computer, in the running app: however long the window
//! took to come, the first press on it does what it says. It takes the
//! check build, so it runs where `ISONOMIC_APP` names one.
#![cfg(unix)]

mod in_the_app;

use std::path::PathBuf;
use std::time::Duration;

use app_driver::{App, Home};
use in_the_app::own_engine::OwnEngine;
use in_the_app::{button, failed, first, quit};
use reports::store::Store;
use reports::watchdog::LIMIT_SECS;
use serde_json::{json, Value};

/// Written as a start begins, just before anything watches how long it takes.
const BEGUN: &str = "reports/launches";

#[test]
#[ignore = "takes the check build ISONOMIC_APP names"]
fn the_first_press_after_a_slow_start_opens_settings() {
    let program = PathBuf::from(std::env::var("ISONOMIC_APP").expect("ISONOMIC_APP names the app"));
    let home = Home::new().expect("a Capsule");
    let engine = OwnEngine::of(&home.capsule()).expect("its engine");
    let walk = || -> Result<(), String> {
        let begun = home.capsule().join(BEGUN);
        // Longer than a window that is already up may stand still.
        let held = Duration::from_secs(LIMIT_SECS + 2);
        let mut app = App::start_held(&program, &home, &begun, held)?;
        println!("the window after {:.1} s", app.started_in.as_secs_f64());
        engine.answers()?;
        button(&mut app, "Settings")?;
        // Time for a notice about the start to come up.
        std::thread::sleep(Duration::from_secs(1));
        let kept = Store::in_capsule(&home.capsule()).pending();
        let kept: Vec<_> = kept.iter().map(|it| &it.document["message"]).collect();
        // Once, and never again.
        let gear = json!({"role": "Button", "name": "Settings"});
        app.call(&json!({"call": "act", "action": "click", "target": gear}))?;
        app.call(&json!({"call": "wait", "until": "idle", "limit": 15000}))?;
        let tree = app.call(&json!({"call": "tree"}))?;
        let page = |node: &Value| node["role"] == "TreeItem";
        if first(&tree["nodes"], &page).is_none() {
            return Err(format!(
                "the press did not open Settings; reports: {kept:?}"
            ));
        }
        if !kept.is_empty() {
            return Err(format!("a slow start was reported: {kept:?}"));
        }
        quit(app, &engine)
    };
    if let Err(why) = walk() {
        failed(&home, "slow-start", &why);
    }
}
