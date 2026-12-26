// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The test version, running over its own engine and its stand-in sign-in
//! service: a new person signs in with a test address, by the code the
//! window shows, gets to Chat, quits, and is still signed in the next time.
//! It takes the test version's check build, so it runs where `ISONOMIC_APP`
//! names one.

mod in_the_app;

use std::path::PathBuf;

use app_driver::{App, Home};
use in_the_app::own_engine::OwnEngine;
use in_the_app::{button, failed, first, go_on, no_models, press, quit, shows, until, AGAIN_IN};
use serde_json::json;

const EMAIL: &str = "ana@home.test";
const SAYS: &str = "This test version sends no mail. The code for ana@home.test is ";
const SIGN_IN: &str = "onboarding-sign-in";
/// The steps after signing in, and what is pressed there to go on.
const AFTER: [(&str, &str); 4] = [
    ("onboarding-created", "onboarding-next"),
    ("onboarding-models", "onboarding-next"),
    ("onboarding-links", "onboarding-next"),
    ("onboarding-finish", "onboarding-next"),
];

/// A scratch Capsule. On a Mac its keys go where a person's do, in the
/// computer's key store; a Linux machine that runs tests has none.
fn home() -> Home {
    let home = Home::new().and_then(Home::not_set_up).expect("a Capsule");
    match cfg!(target_os = "macos") {
        true => home.with("ISONOMIC_KEY_STORE", ""),
        false => home,
    }
}

/// What the card for the code says about it.
fn about_the_code(app: &mut App) -> Result<String, String> {
    let tree = app.call(&json!({"call": "tree"}))?;
    let card = first(&tree["nodes"], &|node| {
        node["id"] == "onboarding-email-code"
    });
    let name = card.and_then(|card| card["name"].as_str());
    Ok(name.unwrap_or_default().to_owned())
}

fn type_in(app: &mut App, text: &str) -> Result<(), String> {
    app.call(&json!({"call": "type", "text": text})).map(drop)
}

fn sign_in(app: &mut App) -> Result<(), String> {
    until("the first screen", || shows(app, "onboarding-new-account"))?;
    go_on(
        app,
        ("onboarding", "onboarding-new-account"),
        "onboarding-terms",
    )?;
    go_on(app, ("onboarding-terms", "onboarding-accept"), SIGN_IN)?;
    // The address field is there, with the cursor in it.
    until("the address", || shows(app, "onboarding-email-address"))?;
    type_in(app, EMAIL)?;
    go_on(
        app,
        (SIGN_IN, "onboarding-email-continue"),
        "onboarding-email-code",
    )?;
    let mut said = String::new();
    let shown = until("the code", || {
        said = about_the_code(app)?;
        Ok(said.starts_with(SAYS))
    });
    shown.map_err(|why| format!("{why}; the window says {said:?}"))?;
    let digits = said[SAYS.len()..].chars().filter(char::is_ascii_digit);
    let code: String = digits.collect();
    type_in(app, &code)?;
    until("the step after signing in", || shows(app, AFTER[0].0))
}

#[test]
#[ignore = "takes the test version's check build ISONOMIC_APP names"]
fn a_test_account_signs_in_gets_to_chat_and_stays_signed_in() {
    let program = PathBuf::from(std::env::var("ISONOMIC_APP").expect("ISONOMIC_APP names the app"));
    let home = home();
    let engine = OwnEngine::of(&home.capsule()).expect("its engine");
    let walk = || -> Result<(), String> {
        let mut app = App::start(&program, &home)?;
        engine.answers()?;
        app.call(&json!({"call": "window", "size": [1280, 800]}))?;
        sign_in(&mut app)?;
        println!("signed in");
        for pair in AFTER.windows(2) {
            if pair[0].0 == "onboarding-models" {
                no_models(&mut app)?;
            }
            go_on(&mut app, pair[0], pair[1].0)?;
        }
        std::thread::sleep(AGAIN_IN);
        press(&mut app, AFTER[AFTER.len() - 1])?;
        app.next_window()?;
        button(&mut app, "Send")?;
        println!("Chat");
        quit(app, &engine)?;

        let mut app = App::start(&program, &home)?;
        engine.answers()?;
        button(&mut app, "Settings")?;
        let account = engine.account()?;
        if account.as_deref() != Some(EMAIL) {
            return Err(format!("signed in as {account:?} the next time"));
        }
        println!("still signed in");
        quit(app, &engine)
    };
    if let Err(why) = walk() {
        failed(&home, "test-version", &why);
    }
}
