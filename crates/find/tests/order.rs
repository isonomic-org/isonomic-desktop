// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What is found for a text, and in which order.

mod support;

use find::{Class, Habits, Here, ItemKey, Query};
use support::{find, item, titles, with_words, DAY, NOW};

/// A text, the titles there are, and those found, in order. Every title is
/// its own item, never edited and never chosen.
const CASES: &[(&str, &[&str], &[&str])] = &[
    // The title itself, then its start, then the starts of words, then inside.
    (
        "launch plan",
        &["Launch planning notes", "Launch plan"],
        &["Launch plan", "Launch planning notes"],
    ),
    (
        "lau pl",
        &["Laundry", "Play launch", "Launch plan"],
        &["Launch plan", "Play launch"],
    ),
    ("plan lau", &["Launch plan"], &["Launch plan"]),
    (
        "lab",
        &["Collab", "Lab notes", "Lab", "The lab"],
        &["Lab", "Lab notes", "The lab", "Collab"],
    ),
    (
        "note",
        &["Keynote", "Notes", "Lab notes"],
        &["Notes", "Lab notes", "Keynote"],
    ),
    (
        "set",
        &["Reset", "Open Settings", "Settings"],
        &["Settings", "Open Settings", "Reset"],
    ),
    (
        "a",
        &["Beta", "Agent", "Lab A"],
        &["Agent", "Lab A", "Beta"],
    ),
    // Case, accents, width and spaces.
    ("LAUNCH", &["launch plan"], &["launch plan"]),
    ("resume", &["Résumé 2026"], &["Résumé 2026"]),
    ("résumé", &["Resume"], &["Resume"]),
    ("naive cafe", &["Café naïve"], &["Café naïve"]),
    ("strasse", &["Straße"], &[]),
    ("straß", &["Straße"], &["Straße"]),
    ("istanbul", &["İstanbul"], &["İstanbul"]),
    ("οδος", &["ΟΔΟΣ"], &["ΟΔΟΣ"]),
    ("ｌａｂ", &["Lab notes"], &["Lab notes"]),
    ("file", &["ﬁle list"], &["ﬁle list"]),
    ("  launch   plan  ", &["Launch plan"], &["Launch plan"]),
    ("launch plan", &["Launch\u{a0}plan"], &["Launch\u{a0}plan"]),
    ("launchplan", &["Launch plan"], &[]),
    ("lau\u{200b}nch", &["Launch"], &["Launch"]),
    // No scattered letters.
    ("lp", &["Launch plan"], &[]),
    ("lnch", &["Launch plan"], &[]),
    ("stgs", &["Settings"], &[]),
    // Every word typed has to be there.
    ("launch zebra", &["Launch plan"], &[]),
    ("plan plan", &["Launch plan"], &[]),
    ("plan plan", &["Plan of the plan"], &["Plan of the plan"]),
    ("la lab", &["Lab labour"], &["Lab labour"]),
    ("la lab", &["Lab two"], &[]),
    (
        "pl la",
        &["Launch plan", "Plan", "Plan a launch"],
        &["Launch plan", "Plan a launch"],
    ),
    // A part of a word and more: only as it stands.
    ("nch pl", &["Launch plan", "Plan"], &["Launch plan"]),
    ("nch la", &["Launch plan"], &[]),
    // What stands between words.
    (
        "plan",
        &["launch-plan", "launch_plan", "launch/plan"],
        &["launch-plan", "launch/plan", "launch_plan"],
    ),
    (
        "launch-plan",
        &["Launch plan", "launch-plan v2"],
        &["launch-plan v2"],
    ),
    ("c++", &["C++ notes", "C notes"], &["C++ notes"]),
    ("notes c++", &["C++ notes", "C notes"], &["C++ notes"]),
    (".rs", &["main.rs", "rust"], &["main.rs"]),
    ("rs", &["main.rs"], &["main.rs"]),
    ("(draft)", &["Plan (draft)"], &["Plan (draft)"]),
    ("draft", &["Plan (draft)"], &["Plan (draft)"]),
    ("-", &["a-b", "ab"], &["a-b"]),
    ("&", &["Capsule & storage"], &["Capsule & storage"]),
    (
        "2026",
        &["Q3 2026", "2026 plan", "12026"],
        &["2026 plan", "Q3 2026", "12026"],
    ),
    ("26", &["Plan 2026"], &["Plan 2026"]),
    ("don't", &["Don't panic"], &["Don't panic"]),
    (
        "launch (draft)",
        &["Launch plan (draft)"],
        &["Launch plan (draft)"],
    ),
    ("launch 🚀", &["🚀 Launch"], &["🚀 Launch"]),
    ("tm", &["Acme™"], &["Acme™"]),
    ("lab", &["𝐋𝐚𝐛"], &["𝐋𝐚𝐛"]),
    // Other scripts.
    (
        "東京",
        &["東京タワー", "東京", "新東京"],
        &["東京", "東京タワー", "新東京"],
    ),
    ("タワー", &["東京タワー"], &["東京タワー"]),
    ("한", &["한국어"], &["한국어"]),
    ("שלום", &["שלום עולם"], &["שלום עולם"]),
    ("עולם", &["שלום עולם"], &["שלום עולם"]),
    ("привет", &["Привет, мир"], &["Привет, мир"]),
    ("की", &["की", "कु"], &["की"]),
    (
        "🚀",
        &["🚀 Launch", "Launch 🚀", "Launch"],
        &["🚀 Launch", "Launch 🚀"],
    ),
    (
        "👩\u{200d}🚀",
        &["Crew 👩\u{200d}🚀"],
        &["Crew 👩\u{200d}🚀"],
    ),
    // More of the title, then nearer its start.
    (
        "lau",
        &["Launch of the new office", "Laundry"],
        &["Laundry", "Launch of the new office"],
    ),
    (
        "pla",
        &["A long name for the plan", "The plan"],
        &["The plan", "A long name for the plan"],
    ),
    (
        "un",
        &["Moving round a", "Bun and others"],
        &["Bun and others", "Moving round a"],
    ),
    // Alike in all: by title.
    (
        "plan",
        &["Plan c", "Plan a", "Plan b"],
        &["Plan a", "Plan b", "Plan c"],
    ),
    // Nothing to look for, or nothing there.
    ("", &["Launch plan"], &[]),
    ("   ", &["Launch plan"], &[]),
    ("\u{200b}", &["Launch plan"], &[]),
    ("plan", &[], &[]),
    ("plan", &["", " ", "\u{200b}"], &[]),
];

#[test]
fn the_table() {
    let mut wrong = Vec::new();
    for (text, there, wanted) in CASES {
        let there = there.iter().map(|title| item(title)).collect();
        let found = titles(&find(text, there, &Habits::new([0; 32]), &Here::default()));
        if found != *wanted {
            wrong.push(format!("{text:?}: {found:?}, not {wanted:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_part_that_matches_is_known() {
    let bold = |text: &str, title: &str| -> Vec<String> {
        let found = find(
            text,
            vec![item(title)],
            &Habits::new([0; 32]),
            &Here::default(),
        );
        let bold = &found[0].found.bold;
        bold.iter()
            .map(|part| title[part.clone()].to_owned())
            .collect()
    };
    assert_eq!(bold("resume", "Résumé 2026"), ["Résumé"]);
    assert_eq!(bold("pl lau", "Launch plan"), ["Lau", "pl"]);
    assert_eq!(bold("unc", "Launch"), ["unc"]);
    assert_eq!(bold("fi", "ﬁle"), ["ﬁ"]);
}

#[test]
fn a_whole_other_name_is_as_good_as_the_start_of_a_title() {
    let appearance = with_words("Appearance", &["dark mode", "theme"]);
    let there = || {
        vec![
            item("Notes about the dark mode"),
            appearance.clone(),
            item("Dark mode sketches"),
            item("Undark modern"),
        ]
    };
    let found = find(
        "dark mode",
        there(),
        &Habits::new([0; 32]),
        &Here::default(),
    );
    // As good as a title that starts with it, and all of its name.
    assert_eq!(
        titles(&found),
        [
            "Appearance",
            "Dark mode sketches",
            "Notes about the dark mode",
            "Undark modern"
        ]
    );
    assert!(found[0].found.bold.is_empty());
    let class = |text| {
        let found = find(
            text,
            vec![appearance.clone()],
            &Habits::new([0; 32]),
            &Here::default(),
        );
        found[0].found.class
    };
    assert_eq!(class("dark"), Class::WordStarts);
    assert_eq!(class("mode"), Class::OtherName);
    assert_eq!(class("appear"), Class::Prefix);
}

#[test]
fn a_mark_in_the_middle_of_a_word_starts_no_word() {
    let there = vec![item("ゴミ")];
    let found = find("ミ", there, &Habits::new([0; 32]), &Here::default());
    assert_eq!(found[0].found.class, Class::Inside);
}

#[test]
fn what_was_chosen_for_a_text_comes_first_but_after_the_title_itself() {
    let mut habits = Habits::new([7; 32]);
    let mut choose = |text: &str, title: &str| {
        habits.choose(&Query::new(text), &item(title).key, NOW);
    };
    choose("la", "Lab notes");
    choose("launch", "Pre-launch ideas");
    choose("co", "Collab");
    let order = |text: &str, there: &[&str]| {
        let there = there.iter().map(|title| item(title)).collect();
        titles(&find(text, there, &habits, &Here::default()))
    };
    assert_eq!(
        order("la", &["Launch plan", "Lab notes"]),
        ["Lab notes", "Launch plan"]
    );
    assert_eq!(
        order("LA ", &["Launch plan", "Lab notes"]),
        ["Lab notes", "Launch plan"]
    );
    assert_eq!(
        order("launch", &["Launch plan", "Pre-launch ideas", "Launch"]),
        ["Launch", "Pre-launch ideas", "Launch plan"]
    );
}

#[test]
fn a_choice_for_the_start_of_a_text_lifts_by_one_class() {
    let mut habits = Habits::new([7; 32]);
    habits.choose(&Query::new("la"), &item("Collab").key, NOW);
    let order = |text: &str, there: &[&str]| {
        let there = there.iter().map(|title| item(title)).collect();
        titles(&find(text, there, &habits, &Here::default()))
    };
    // From inside to the starts of words: still under a title that starts so.
    assert_eq!(
        order("lab", &["Collab", "Lab notes"]),
        ["Lab notes", "Collab"]
    );
    assert_eq!(order("lab", &["The lab", "Collab"]), ["Collab", "The lab"]);
    // Never into the title itself.
    habits.choose(&Query::new("l"), &item("Lab notes").key, NOW);
    let there = vec![item("Lab notes"), item("Lab")];
    let found = find("lab", there, &habits, &Here::default());
    assert_eq!(titles(&found), ["Lab", "Lab notes"]);
}

#[test]
fn habit_orders_a_class_and_does_not_leave_it() {
    let mut habits = Habits::new([7; 32]);
    for _ in 0..50 {
        habits.choose(&Query::new(""), &item("Pre-launch ideas").key, NOW);
        habits.choose(&Query::new(""), &item("Chat with legal").key, NOW);
    }
    habits.choose(&Query::new(""), &item("Launch poster and more").key, NOW);
    let order = |text: &str, there: &[&str]| {
        let there = there.iter().map(|title| item(title)).collect();
        titles(&find(text, there, &habits, &Here::default()))
    };
    assert_eq!(
        order("chat", &["Chat with legal", "Chat"]),
        ["Chat", "Chat with legal"]
    );
    assert_eq!(
        order(
            "launch",
            &["Pre-launch ideas", "Launch plan", "Launch poster and more"]
        ),
        ["Launch poster and more", "Launch plan", "Pre-launch ideas"]
    );
}

#[test]
fn the_app_on_screen_and_a_newer_edit_come_first_among_equals() {
    let edited = |title: &str, home: &str, days: i64| {
        let mut item = item(title);
        item.home = Some(home.into());
        item.changed = Some(NOW - days * DAY);
        item
    };
    let there = vec![
        edited("Plan 1", "docs", 60),
        edited("Plan 2", "docs", 1),
        edited("Plan 3", "chat", 1),
    ];
    let here = Here {
        app: Some("chat".into()),
    };
    let found = find("plan", there, &Habits::new([0; 32]), &here);
    assert_eq!(titles(&found), ["Plan 3", "Plan 2", "Plan 1"]);
}

#[test]
fn an_item_of_the_same_name_in_another_place_is_another_item() {
    let mut habits = Habits::new([7; 32]);
    let mut there = vec![item("Chat"), item("Chat")];
    there[1].key = ItemKey::new("docs", "chat");
    habits.choose(&Query::new("chat"), &there[1].key, NOW);
    let found = find("chat", there, &habits, &Here::default());
    assert_eq!(found[0].candidate.key.source, "docs");
}
