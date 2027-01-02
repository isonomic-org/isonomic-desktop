// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs the stories in `qa/stories`: what a person does in Settings, in
//! first use and in the main window, step by step, and what must hold
//! after. Each runs in a
//! window of its own with nothing painted, over an engine, an account
//! service and a settings store that the story scripts, and works the
//! window through the automation port only.
//!
//! `STORIES=models` runs the stories whose id or page holds that word;
//! commas part several. `SHOW=1` writes down what the window showed at the
//! end of each, as a failure always does. qa/stories/README.md says how a
//! story is written.

extern crate ui as gpui;

mod behind;
mod break_it;
mod engine;
mod expect;
mod first_use;
mod given;
mod host;
mod in_app;
mod in_view;
#[path = "../support/inventory.rs"]
mod inventory;
mod link_rows;
mod looks;
mod own_engine;
mod paint;
mod report;
mod script;
mod stand_ins;
mod steps;
mod story;
mod tabs;
mod tree;
mod windows;
mod world;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use report::Outcome;
use steps::{Run, MAC_VERBS, VERBS};
use story::Story;
use tree::Tree;
use world::World;
use yaml_rust2::Yaml;

/// Why a story did not hold.
struct Broke {
    /// The step it stopped at.
    at: String,
    why: String,
}

impl From<String> for Broke {
    fn from(why: String) -> Self {
        let at = "the start".into();
        Self { at, why }
    }
}

/// Run `story` in a window of its own, or in the running app.
fn run(story: &Story, in_the_app: bool) -> Result<Vec<String>, Broke> {
    if let Some(why) = in_app::needs_a_stand_in(story).filter(|_| in_the_app) {
        return Err(why.into());
    }
    let mut fixture = story::fixture(&story.fixture)?;
    if !story.given.is_null() {
        story::over(&mut fixture, &story.given);
    }
    let mut run = Run {
        world: World::new(fixture, in_the_app)?,
        before: None,
        unchecked: Vec::new(),
    };
    let mut ran = Ok(());
    for (n, step) in story.steps.iter().enumerate() {
        ran = run.step(step).map_err(|why| {
            let at = format!("step {}: {step}", n + 1);
            Broke { at, why }
        });
        if ran.is_err() {
            break;
        }
    }
    if ran.is_ok() {
        let mut checks = story.backend.iter();
        ran = checks.try_for_each(|check| {
            let at = "behind the window".into();
            expect::all(&mut run, check).map_err(|why| Broke { at, why })
        });
    }
    if ran.is_err() || std::env::var_os("SHOW").is_some() {
        if let Ok(tree) = run.world.tree() {
            let calls = run.world.calls();
            keep(&story.id, &tree, &calls);
        }
        if let Some(real) = &mut run.world.real {
            real.keep(&report::folder().join("app").join(&story.id));
        }
    }
    ran?;
    run.unchecked.sort();
    run.unchecked.dedup();
    Ok(run.unchecked)
}

/// Write down what the window showed, to read why a story failed.
fn keep(id: &str, tree: &Tree, calls: &str) {
    let mut text = String::new();
    for node in &tree.nodes {
        let bounds = node.bounds.map(|side| side as i64);
        let _ = writeln!(
            text,
            "{} | {} | {:?} | {:?} | {:?} | {} | {bounds:?}",
            node.path, node.role, node.name, node.value, node.description, node.state
        );
    }
    for drawn in &tree.texts {
        let bounds = drawn.bounds.map(|side| side as i64);
        let _ = writeln!(text, "{} : {:?} {bounds:?}", drawn.path, drawn.text);
    }
    for run in tree.painted.iter().flatten() {
        let bounds = run.bounds.map(|side| side as i64);
        let cut = if run.cut { "cut" } else { "" };
        let _ = writeln!(text, "P {:?} {bounds:?} {:?} {cut}", run.text, run.contrast);
    }
    let _ = writeln!(text, "\ncalls:\n{calls}");
    let folder = report::folder().join("windows");
    let kept = std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(folder.join(format!("{id}.txt")), text));
    if let Err(e) = kept {
        eprintln!("{id}: its window was not kept: {e}");
    }
}

fn outcome(story: &Story, in_the_app: bool) -> Outcome {
    if let Some(unrun) = Outcome::unrun(story) {
        return unrun;
    }
    let ran = catch_unwind(AssertUnwindSafe(|| run(story, in_the_app))).unwrap_or_else(|panic| {
        let words = panic.downcast_ref::<String>().cloned();
        let words = words.or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()));
        let why = format!("it panicked: {}", words.unwrap_or_default());
        Err(Broke::from(why))
    });
    match (ran, &story.known) {
        (Ok(_), Some(known)) => {
            let why = &known.why;
            Outcome::Failed(format!("it holds now, so take its `known` away: {why}"))
        }
        (Ok(unchecked), None) => Outcome::held(story, unchecked),
        (Err(Broke { at, why }), Some(known)) if why.starts_with(&known.fails) => {
            Outcome::Known(format!("{} ({at}: {why})", known.why))
        }
        (Err(Broke { at, why }), _) => Outcome::Failed(format!("{at}: {why}")),
    }
}

fn stories() -> Vec<Story> {
    story::all().unwrap_or_else(|e| panic!("{e}"))
}

/// The stories `STORIES` names, if it names any.
fn chosen(stories: &[Story]) -> Option<Vec<Story>> {
    let only = std::env::var("STORIES").ok()?;
    let words: Vec<&str> = only.split(',').collect();
    let named = |story: &Story, word: &str| story.id.contains(word) || story.page == word;
    for word in &words {
        let held = stories.iter().any(|story| named(story, word));
        assert!(held && !word.is_empty(), "no story is called {word:?}");
    }
    let chosen = stories
        .iter()
        .filter(|story| words.iter().any(|word| named(story, word)));
    Some(chosen.cloned().collect())
}

#[test]
fn the_stories_hold() {
    let stories = stories();
    let stories = chosen(&stories).unwrap_or(stories);
    let next = AtomicUsize::new(0);
    let results = Mutex::new(BTreeMap::new());
    let at_once = std::thread::available_parallelism().map_or(2, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..at_once {
            scope.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(story) = stories.get(n) else { break };
                let outcome = outcome(story, false);
                results.lock().unwrap().insert(n, (story.clone(), outcome));
            });
        }
    });
    let results: Vec<_> = results.into_inner().unwrap().into_values().collect();
    report::write("Stories", &results).unwrap();
    none_failed(&results, "windows");
}

/// One after another, each in an app and a Capsule of its own: the app has
/// the keyboard and the screen to itself.
#[test]
#[ignore = "runs the check build that ISONOMIC_APP names"]
fn the_smoke_stories_hold_in_the_app() {
    let stories = stories();
    let smoke = |story: &&Story| story.tags.iter().any(|tag| tag == "smoke");
    let stories =
        chosen(&stories).unwrap_or_else(|| stories.iter().filter(smoke).cloned().collect());
    assert!(!stories.is_empty(), "no story is tagged smoke");
    let results: Vec<_> = stories
        .into_iter()
        .map(|story| {
            let outcome = outcome(&story, true);
            eprintln!("{}: {outcome:?}", story.id);
            (story, outcome)
        })
        .collect();
    let title = format!("Settings stories in the app, {}", std::env::consts::OS);
    report::write(&title, &results).unwrap();
    none_failed(&results, "app");
}

/// `left` is the folder of the results that has what failed stories left.
fn none_failed(results: &[(Story, Outcome)], left: &str) {
    let failed: Vec<String> = results
        .iter()
        .filter_map(|(story, outcome)| match outcome {
            Outcome::Failed(why) => Some(format!("{}: {why}", story.id)),
            _ => None,
        })
        .collect();
    assert!(
        failed.is_empty(),
        "{} of {} stories failed; what they left is in {}\n{}",
        failed.len(),
        results.len(),
        report::folder().join(left).display(),
        failed.join("\n")
    );
}

/// The ids of the pages that come later, and of every screen's later rows.
fn later(inventory: &Yaml) -> BTreeSet<String> {
    fn names(list: &Yaml) -> impl Iterator<Item = &str> {
        list.as_vec().into_iter().flatten().filter_map(Yaml::as_str)
    }
    let pages = names(&inventory["later-pages"]).map(|page| format!("settings.{page}"));
    let screens = inventory["screens"].as_hash().expect("screens");
    let rows = screens.iter().flat_map(|(_, screen)| {
        let id = screen["id"].as_str().unwrap_or_default();
        names(&screen["later"]).map(move |row| format!("{id}.{row}"))
    });
    pages.chain(rows).collect()
}

#[test]
fn every_id_in_the_inventory_has_a_story() {
    let mut listed = inventory::items();
    listed.extend(inventory::app_items());
    let ids: BTreeSet<&str> = listed.iter().map(|item| item.id.as_str()).collect();
    let stories = stories();
    let covered: BTreeSet<&str> = stories
        .iter()
        .flat_map(|story| story.covers.iter().map(|(id, _)| id.as_str()))
        .collect();
    // The later pages and rows are listed by name only.
    let later = later(&inventory::inventory());
    let unknown = covered.difference(&ids).filter(|id| !later.contains(**id));
    let unknown: Vec<_> = unknown.collect();
    assert!(unknown.is_empty(), "not in the inventory: {unknown:?}");
    let missed: Vec<_> = ids.difference(&covered).collect();
    assert!(missed.is_empty(), "no story covers {missed:?}");
}

#[test]
fn a_story_is_blocked_only_while_what_it_needs_is_not_built() {
    let built: BTreeSet<String> = inventory::items()
        .into_iter()
        .chain(inventory::app_items())
        .filter(|item| item.status == "built")
        .map(|item| item.id)
        .collect();
    let wrong: Vec<String> = stories()
        .into_iter()
        .filter(|story| {
            let why = story.blocked.as_deref().unwrap_or_default();
            why.starts_with("Not built") && story.covers.iter().all(|(id, _)| built.contains(id))
        })
        .map(|story| story.id)
        .collect();
    assert!(wrong.is_empty(), "built, so no longer blocked: {wrong:?}");
}

#[test]
fn stories_are_written_as_the_runner_reads_them() {
    let mut seen = BTreeSet::new();
    let mut wrong = Vec::new();
    for story in stories() {
        if !seen.insert(story.id.clone()) {
            wrong.push(format!("{}: twice", story.id));
        }
        if let Err(e) = story::fixture(&story.fixture) {
            wrong.push(format!("{}: {e}", story.id));
        }
        if let Some(why) = &story.blocked {
            let kinds = ["Not built: ", "Not drawn: ", "Not here: "];
            if !kinds.iter().any(|kind| why.starts_with(kind)) {
                wrong.push(format!("{}: blocked by {why:?}", story.id));
            }
        }
        // A row counted as off is checked to be off.
        let off = ["later", "not-available"];
        let says_off = story.tags.iter().any(|tag| off.contains(&tag.as_str()));
        let mut checks = story.steps.iter().map(|step| &step["expect"]);
        if says_off && !checks.any(|check| !check["disabled"].is_null()) {
            wrong.push(format!("{}: nothing checks that it is off", story.id));
        }
        let on_a_mac = story.layer != story::HERE;
        let known = |verb: &str| VERBS.contains(&verb) || on_a_mac && MAC_VERBS.contains(&verb);
        for step in &story.steps {
            let verbs: Vec<&String> = step
                .as_object()
                .into_iter()
                .flatten()
                .map(|(v, _)| v)
                .collect();
            match verbs[..] {
                [verb] if known(verb) => {}
                _ => wrong.push(format!("{}: {step}", story.id)),
            }
            // A story points at things by id or by name, never by place.
            if ["\"x\":", "\"y\":", "\"position\""]
                .iter()
                .any(|k| step.to_string().contains(k))
            {
                wrong.push(format!("{}: a place on the screen in {step}", story.id));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
