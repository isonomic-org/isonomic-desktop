// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the running app costs, and whether it lasts: how long it takes to
//! start and to turn a page, what it does when nobody touches it, whether
//! starting and quitting it many times leaves anything behind, and whether
//! a long session makes it grow. It runs the check build `ISONOMIC_APP`
//! names, over its real engine, and is asked for by name
//! (`qa/stories/README.md`).
//!
//! Each measure is a line of `target/qa/perf.tsv`, beside its ratio to the
//! run `ISONOMIC_PERF_BEFORE` names. A measure with a limit of its own fails
//! the run over that; any other when it is a fifth worse than before.
#![cfg(unix)]

#[path = "settings_stories/own_engine.rs"]
mod own_engine;
#[path = "stress/processes.rs"]
mod processes;
#[path = "stress/sheet.rs"]
mod sheet;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use app_driver::{App, Home};
use own_engine::OwnEngine;
use processes::Family;
use serde_json::{json, Value};
use sheet::Sheet;

/// Pages near the top of the sidebar, which every screen shows.
const PAGES: [&str; 4] = [
    "Appearance",
    "Keyboard shortcuts",
    "Notifications",
    "General",
];
/// The search field above them.
const SEARCH: &str = "Search...";
/// How often each page is opened for the time it takes.
const TURNS: usize = 20;
/// How long nobody touches the window.
const LEFT_ALONE: Duration = Duration::from_secs(30);
/// Sizes the window goes through in the long session.
const SIZES: [(u32, u32); 3] = [(720, 600), (1000, 700), (900, 650)];

struct Running {
    app: App,
    engine: OwnEngine,
    home: Home,
    /// From the start to a window that answers, and to an engine that does.
    window: Duration,
    usable: Duration,
}

impl Running {
    fn start() -> Result<Self, String> {
        let program = std::env::var_os("ISONOMIC_APP").ok_or("ISONOMIC_APP names no program")?;
        let home = Home::new().map_err(|e| e.to_string())?;
        let engine = OwnEngine::of(&home.capsule())?;
        let started = Instant::now();
        let app = App::start(&PathBuf::from(program), &home)?;
        engine.answers()?;
        Ok(Self {
            window: app.started_in,
            usable: started.elapsed(),
            app,
            engine,
            home,
        })
    }

    /// Quit it, and wait until its engine has gone too.
    fn quit(self) -> Result<(), String> {
        let status = self.app.quit()?;
        self.engine.ends()?;
        drop(self.home);
        status
            .success()
            .then_some(())
            .ok_or_else(|| format!("the app ended with {status}"))
    }

    fn press(&mut self, role: &str, name: &str) -> Result<(), String> {
        let wanted = json!({"role": role, "name": name});
        let comes = json!({"call": "wait", "until": "present", "target": wanted, "limit": 15000});
        let came = self.app.call(&comes);
        let tree = self.app.call(&json!({"call": "tree"}))?;
        let path = path_of(&tree["nodes"], role, name).ok_or_else(|| {
            let there = names(&tree["nodes"], role).join(", ");
            format!("{role} {name:?} is not on show ({came:?}); there is: {there}")
        })?;
        let target = json!({"path": path});
        self.app
            .call(&json!({"call": "act", "action": "click", "target": target}))?;
        self.app
            .call(&json!({"call": "wait", "until": "idle", "limit": 15000}))
            .map(drop)
    }

    fn call(&mut self, request: Value) -> Result<(), String> {
        self.app.call(&request).map(drop)
    }
}

/// Where the first control with `role` and `name` is.
fn path_of(nodes: &Value, role: &str, name: &str) -> Option<Value> {
    nodes.as_array()?.iter().find_map(|node| {
        if node["role"] == role && node["name"] == name {
            return Some(node["path"].clone());
        }
        path_of(&node["children"], role, name)
    })
}

/// The names of every control with `role`.
fn names(nodes: &Value, role: &str) -> Vec<String> {
    let nodes = nodes.as_array().into_iter().flatten();
    let one = |node: &Value| {
        let own = node["name"]
            .as_str()
            .filter(|_| node["role"] == role)
            .map(str::to_owned);
        own.into_iter().chain(names(&node["children"], role))
    };
    nodes.flat_map(one).collect()
}

fn number(name: &str, otherwise: u64) -> u64 {
    let asked = std::env::var(name).ok();
    asked.and_then(|n| n.parse().ok()).unwrap_or(otherwise)
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.
}

/// The one in the middle.
fn middle(mut of: Vec<f64>) -> f64 {
    of.sort_by(f64::total_cmp);
    of[of.len() / 2]
}

/// Starting and quitting, again and again: what each start takes, and that
/// the last ones are no slower than the first.
fn starts(sheet: &mut Sheet) -> Result<(), String> {
    let rounds = number("ISONOMIC_STRESS_STARTS", 10).max(4) as usize;
    let (mut window, mut usable) = (Vec::new(), Vec::new());
    for round in 1..=rounds {
        let running = Running::start().map_err(|e| format!("start {round}: {e}"))?;
        window.push(ms(running.window));
        usable.push(ms(running.usable));
        let app = Family::of(running.app.id())?;
        running.quit().map_err(|e| format!("quit {round}: {e}"))?;
        let left = app.still_running()?;
        if !left.is_empty() {
            return Err(format!("quit {round} left running: {}", left.join(", ")));
        }
    }
    let few = (rounds / 4).max(2);
    // The very first start also fills the system's caches.
    let first = middle(window[1..=few].to_vec());
    let last = middle(window[rounds - few..].to_vec());
    sheet.add("start to the window, ms", rounds, middle(window));
    sheet.add("start to the engine's answer, ms", rounds, middle(usable));
    sheet.limit("last starts over the first", rounds, last / first, 1.2);
    Ok(())
}

fn pages(running: &mut Running, sheet: &mut Sheet) -> Result<(), String> {
    running.press("Button", "Settings")?;
    let tree = running.app.call(&json!({"call": "tree"}))?;
    println!("pages: {}", names(&tree["nodes"], "TreeItem").join(", "));
    let mut took = Vec::new();
    for _ in 0..TURNS {
        for page in PAGES {
            let asked = Instant::now();
            running.press("TreeItem", page)?;
            took.push(ms(asked.elapsed()));
        }
    }
    sheet.add("turning a Settings page, ms", took.len(), middle(took));
    Ok(())
}

/// What the window does while nobody touches it.
fn alone(running: &mut Running, sheet: &mut Sheet) -> Result<(), String> {
    running.press("TreeItem", "General")?;
    let before = processes::worked(running.app.id())?;
    std::thread::sleep(LEFT_ALONE);
    let worked = processes::worked(running.app.id())?.saturating_sub(before);
    let share = 100. * worked.as_secs_f64() / LEFT_ALONE.as_secs_f64();
    let seconds = LEFT_ALONE.as_secs() as usize;
    sheet.limit("the window left alone, % of a core", seconds, share, 1.);
    Ok(())
}

/// A person who never stops: several pages, words in the search field,
/// another size, and round again.
fn session(running: &mut Running, sheet: &mut Sheet) -> Result<(), String> {
    let minutes = number("ISONOMIC_STRESS_MINUTES", 5);
    let seconds = minutes
        .checked_mul(60)
        .ok_or("session duration is too large")?;
    let whole = Duration::from_secs(seconds);
    let started = Instant::now();
    let mut warm = None;
    let mut rounds = 0;
    while started.elapsed() < whole {
        for page in PAGES {
            running.press("TreeItem", page)?;
        }
        running.press("TextInput", SEARCH)?;
        running.call(json!({"call": "type", "text": "memory"}))?;
        let select_all = if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        };
        for key in [select_all, "backspace"] {
            running.call(json!({"call": "key", "keys": key}))?;
        }
        running.press("TreeItem", "General")?;
        let (w, h) = SIZES[rounds % SIZES.len()];
        running.call(json!({"call": "window", "size": [w, h]}))?;
        running.press("TreeItem", "Appearance")?;
        rounds += 1;
        // The first part fills caches; growth is counted from there.
        if warm.is_none() && started.elapsed() > whole / 4 {
            warm = Some(processes::holds(running.app.id())?);
        }
    }
    running.engine.answers()?;
    let warm = warm.ok_or("the session was too short")?;
    let now = processes::holds(running.app.id())?;
    sheet.add("the window's memory at the end, MB", rounds, now.memory);
    let grew = now.memory - warm.memory;
    sheet.limit("the window's memory gained, MB", rounds, grew, 50.);
    let share = now.memory / warm.memory;
    sheet.limit("the window's memory, end over start", rounds, share, 1.1);
    sheet.add("the engine's memory at the end, MB", rounds, now.theirs);
    let more = now.files as f64 - warm.files as f64;
    sheet.limit("the window's open files gained", rounds, more, 5.);
    let more = now.started as f64 - warm.started as f64;
    sheet.limit("processes gained in the session", rounds, more, 0.);
    Ok(())
}

#[test]
#[ignore = "takes the check build ISONOMIC_APP names, and minutes"]
fn the_app_lasts() {
    let mut sheet = Sheet::new();
    let mut wrong = Vec::new();
    wrong.extend(starts(&mut sheet).err());
    match Running::start() {
        Err(why) => wrong.push(why),
        Ok(mut running) => {
            for part in [pages, alone, session] {
                if let Err(why) = part(&mut running, &mut sheet) {
                    wrong.push(why);
                    break;
                }
            }
            wrong.extend(running.quit().err());
        }
    }
    wrong.extend(sheet.write());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_nested_control_is_found_by_both_its_name_and_role() {
    let nodes = json!([
        {"name":"Settings", "role":"Label", "path":"title"},
        {"role":"Group", "children":[
            {"name":"Search", "role":"Button", "path":"search"},
            {"name":"Settings", "role":"Button", "path":"gear"}
        ]}
    ]);
    assert_eq!(path_of(&nodes, "Button", "Settings"), Some(json!("gear")));
    assert_eq!(path_of(&nodes, "Button", "Missing"), None);
    assert_eq!(names(&nodes, "Button"), ["Search", "Settings"]);
}
