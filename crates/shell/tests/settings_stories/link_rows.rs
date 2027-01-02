// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The library's link rows do not say when they have the focus, so
//! `tab_through` can only count their stops. This presses Enter on each
//! such stop of About and checks that all six link rows act. That is the
//! check that they are Tab stops: the count alone has room to spare.

use std::collections::BTreeSet;
use std::sync::atomic::Ordering;

use serde_json::json;

use crate::steps::Run;
use crate::story;
use crate::world::World;

const PAGES: [&str; 4] = ["whats-new", "terms", "privacy-policy", "licences"];

/// About's first control, which says when it has the focus.
const FIRST: &str = "settings.about.versions.copy";

#[test]
fn about_s_links_open_from_the_keyboard() {
    let run = Run {
        world: World::new(story::fixture("defaults").unwrap(), false).unwrap(),
        before: None,
        unchecked: Vec::new(),
    };
    let mut world = run.world;
    let search = "window-backdrop/root/settings/settings.window/resizable-panel-0/\
                  settings-sidebar/header";
    let mut opened = BTreeSet::new();
    // The n-th stop that says nothing, for each n until all have opened.
    for n in 1..=20 {
        world.go("settings/about", None).unwrap();
        let tree = world.tree().unwrap();
        let field = tree
            .nodes
            .iter()
            .find(|node| node.role == "TextInput" && node.path.starts_with(search))
            .expect("the search field");
        let click = json!({"call": "act", "action": "click", "target": {"path": field.path}});
        world.call(click).unwrap();
        // The sidebar's rows come first and say nothing either: start
        // counting at the page's own first control.
        for _ in 0..100 {
            world.press(&["tab"]).unwrap();
            let tree = world.tree().unwrap();
            if focused(&tree).is_some_and(|path| path.ends_with(FIRST)) {
                break;
            }
        }
        let mut silent = 0;
        for _ in 0..100 {
            world.press(&["tab"]).unwrap();
            let tree = world.tree().unwrap();
            if focused(&tree).is_none() {
                silent += 1;
                if silent == n {
                    break;
                }
            }
        }
        world.press(&["enter"]).unwrap();
        let tree = world.tree().unwrap();
        // Acknowledgements and Report a problem open something of the
        // window's, which the story's world counts.
        let reported = world.reported.load(Ordering::SeqCst);
        if reported > 0 {
            opened.insert("report-problem");
        }
        if world.pressed.load(Ordering::SeqCst) > reported {
            opened.insert("acknowledgements");
        }
        for page in PAGES {
            let shown = format!("settings.about.{page}.page");
            if tree.nodes.iter().any(|node| node.path.ends_with(&shown)) {
                opened.insert(page);
            }
        }
        if opened.len() == PAGES.len() + 2 {
            return;
        }
    }
    panic!("Tab and Enter opened only {opened:?}");
}

/// The path of what says it has the focus, if anything does.
fn focused(tree: &crate::tree::Tree) -> Option<&str> {
    tree.nodes
        .iter()
        .find(|node| node.is("focused") == Some(true))
        .map(|node| node.path.as_str())
}
