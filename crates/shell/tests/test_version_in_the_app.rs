// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The test version, running over its own engine: a new person signs in
//! with a test address, gets to Chat, quits, and is still signed in the next
//! time. It takes the test version's check build, so it runs where
//! `ISONOMIC_APP` names one.
//!
//! With the stand-in sign-in service the code is the one the window shows.
//! Where `ISONOMIC_TEST_SIGN_IN_URL` and `ISONOMIC_TEST_SIGN_IN_KEY` name a
//! hosted test service, the app signs in there, and the code is read from
//! that service's test mail for a new address, as only a test can.

mod in_the_app;

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use app_driver::{App, Home};
use in_the_app::own_engine::OwnEngine;
use in_the_app::{button, failed, first, go_on, no_models, press, quit, shows, until, AGAIN_IN};
use serde_json::json;

const EMAIL: &str = "ana@home.test";
const SAYS: &str = "This test version sends no mail. The code for ana@home.test is ";
const URL: &str = "ISONOMIC_TEST_SIGN_IN_URL";
const KEY: &str = "ISONOMIC_TEST_SIGN_IN_KEY";
/// Where a hosted test service keeps the mail to a test address.
const MAIL: &str = "/v1/test/mail/";
/// The header its test key goes in.
const KEY_HEADER: &str = "isonomic-test-key";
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

/// The hosted test service named, with its key.
fn hosted() -> Option<(String, String)> {
    let set = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
    Some((set(URL)?, set(KEY)?))
}

/// The address to sign in with: a new one each run on a hosted service,
/// which keeps its accounts.
fn address() -> String {
    if hosted().is_none() {
        return EMAIL.to_owned();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!(
        "desktop-{:x}@home.test",
        now.as_nanos() ^ u128::from(std::process::id())
    )
}

/// The newest code in the hosted service's test mail to `to`, if any. The
/// key goes to `curl` on its input, so no command line holds it.
fn mailed(url: &str, key: &str, to: &str) -> Result<Option<String>, String> {
    let mut curl = Command::new("curl")
        .args(["-sf", "--max-time", "20", "-H", "@-"])
        .arg(format!("{}{MAIL}{to}", url.trim_end_matches('/')))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // Its errors would name the service's host.
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("curl: {error}"))?;
    let header = format!("{KEY_HEADER}: {key}\n");
    curl.stdin
        .take()
        .map(|mut input| input.write_all(header.as_bytes()));
    let out = curl.wait_with_output().map_err(|error| error.to_string())?;
    if !out.status.success() {
        return Err("the test mail could not be read".into());
    }
    let mail: Vec<serde_json::Value> =
        serde_json::from_slice(&out.stdout).map_err(|_| "the test mail is not a list")?;
    let code = |letter: &serde_json::Value| {
        let digits: String = letter["subject"].as_str()?.chars().take(6).collect();
        (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit())).then_some(digits)
    };
    Ok(mail.iter().rev().find_map(code))
}

/// The code for `to`: from the hosted service's test mail, or as the
/// window shows it.
fn the_code(app: &mut App, to: &str) -> Result<String, String> {
    if let Some((url, key)) = hosted() {
        let mut code = None;
        until("the mailed code", || {
            code = mailed(&url, &key, to)?;
            Ok(code.is_some())
        })?;
        return Ok(code.unwrap_or_default());
    }
    let mut said = String::new();
    let shown = until("the code", || {
        said = about_the_code(app)?;
        Ok(said.starts_with(SAYS))
    });
    shown.map_err(|why| format!("{why}; the window says {said:?}"))?;
    Ok(said[SAYS.len()..]
        .chars()
        .filter(char::is_ascii_digit)
        .collect())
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

fn sign_in(app: &mut App, email: &str) -> Result<(), String> {
    until("the first screen", || shows(app, "onboarding-new-account"))?;
    go_on(
        app,
        ("onboarding", "onboarding-new-account"),
        "onboarding-terms",
    )?;
    go_on(app, ("onboarding-terms", "onboarding-accept"), SIGN_IN)?;
    // The address field is there, with the cursor in it.
    until("the address", || shows(app, "onboarding-email-address"))?;
    type_in(app, email)?;
    go_on(
        app,
        (SIGN_IN, "onboarding-email-continue"),
        "onboarding-email-code",
    )?;
    let code = the_code(app, email)?;
    type_in(app, &code)?;
    until("the step after signing in", || shows(app, AFTER[0].0))
}

#[test]
#[ignore = "takes the test version's check build ISONOMIC_APP names"]
fn a_test_account_signs_in_gets_to_chat_and_stays_signed_in() {
    let program = PathBuf::from(std::env::var("ISONOMIC_APP").expect("ISONOMIC_APP names the app"));
    let home = home();
    let email = address();
    let engine = OwnEngine::of(&home.capsule()).expect("its engine");
    let walk = || -> Result<(), String> {
        let mut app = App::start(&program, &home)?;
        engine.answers()?;
        app.call(&json!({"call": "window", "size": [1280, 800]}))?;
        sign_in(&mut app, &email)?;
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
        if account.as_deref() != Some(email.as_str()) {
            return Err(format!("signed in as {account:?} the next time"));
        }
        println!("still signed in");
        quit(app, &engine)
    };
    if let Err(why) = walk() {
        failed(&home, "test-version", &why);
    }
}
