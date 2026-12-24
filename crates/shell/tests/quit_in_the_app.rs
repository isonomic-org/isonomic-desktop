// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Quitting the running app before its engine answers: the engine must not
//! come up after it. It takes the check build, so it runs where
//! `ISONOMIC_APP` names one.
#![cfg(unix)]

mod in_the_app;

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use app_driver::{App, Home};
use engine_link::{ENGINE_BIN_NAME, ENV_ENGINE_BIN};
use in_the_app::failed;
use in_the_app::own_engine::OwnEngine;

/// How many seconds the slow engine takes to begin.
const SLOW: u32 = 20;
/// By when it would have come up, had nobody stopped it.
const COMES_UP: Duration = Duration::from_secs(40);
/// By when the app has started it.
const BEGINS: Duration = Duration::from_secs(10);

#[test]
#[ignore = "takes the check build ISONOMIC_APP names"]
fn quit_stops_an_engine_that_is_still_starting() {
    let program = PathBuf::from(std::env::var("ISONOMIC_APP").expect("ISONOMIC_APP names the app"));
    let folder = tempfile::tempdir().expect("a folder");
    let slow = folder.path().join("slow-engine");
    let engine = program.with_file_name(ENGINE_BIN_NAME);
    let (begun, went_on) = (folder.path().join("begun"), folder.path().join("went-on"));
    let script = format!(
        "#!/bin/sh\ntouch '{}'\nsleep {SLOW}\ntouch '{}'\nexec '{}'\n",
        begun.display(),
        went_on.display(),
        engine.display()
    );
    std::fs::write(&slow, script).expect("a slow engine");
    let runs = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&slow, runs).expect("one that runs");
    let home = Home::new().expect("a Capsule");
    let home = home.with(ENV_ENGINE_BIN, &slow.display().to_string());
    let engine = OwnEngine::of(&home.capsule()).expect("its engine");
    let walk = || -> Result<(), String> {
        let app = App::start(&program, &home)?;
        let asked = Instant::now();
        while !begun.exists() {
            if asked.elapsed() > BEGINS {
                return Err("the app never started its engine".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let status = app.quit()?;
        if !status.success() {
            return Err(format!("the app ended with {status}"));
        }
        if went_on.exists() {
            return Err("the engine was past its slow start before the app had quit".into());
        }
        engine.stays_away(COMES_UP)
    };
    if let Err(why) = walk() {
        failed(&home, "quit-at-once", &why);
    }
}
