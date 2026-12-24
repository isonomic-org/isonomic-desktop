// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! First use in the running app, over its own engine: from the first screen
//! to Chat, staying local, then quitting and starting again, with no engine
//! left whichever way it ends. It takes the
//! check build, so it runs where `ISONOMIC_APP` names one.

mod in_the_app;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use app_driver::{App, Home};
use in_the_app::own_engine::OwnEngine;
use in_the_app::{
    button, failed, go_on, no_models, press, quit, quit_by_system, shows, until, AGAIN_IN,
};
use serde_json::json;

/// By when an engine nobody stopped would have come up.
const COMES_UP: Duration = Duration::from_secs(20);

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
            go_on(&mut app, here, then)?;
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
        quit_by_system(app, &engine)?;
        println!(
            "ended by the system after {:.1} s",
            started.elapsed().as_secs_f64()
        );

        // Quit at once, with the engine still starting.
        let app = App::start(&program, &home)?;
        app.quit()?;
        engine.stays_away(COMES_UP)?;
        println!(
            "no engine left after {:.1} s",
            started.elapsed().as_secs_f64()
        );
        Ok(())
    };
    if let Err(why) = walk() {
        failed(&home, "first-use", &why);
    }
}
