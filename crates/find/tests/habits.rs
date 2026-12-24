// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Habits fade, stay few, and hold nothing that was typed.

mod support;

use find::{Habits, Here, Query};
use serde_json::json;
use support::{find, item, titles, DAY, NOW};

#[test]
fn an_old_habit_gives_way_to_a_newer_one() {
    let mut habits = Habits::new([1; 32]);
    let none = Query::new("");
    for _ in 0..4 {
        habits.choose(&none, &item("Plan a").key, NOW - 90 * DAY);
    }
    habits.choose(&none, &item("Plan b").key, NOW - DAY);
    let order = |habits: &Habits| -> Vec<String> {
        let there = vec![item("Plan a"), item("Plan b")];
        let found = find("plan", there, habits, &Here::default());
        titles(&found)
    };
    assert_eq!(order(&habits), ["Plan b", "Plan a"]);
    for _ in 0..4 {
        habits.choose(&none, &item("Plan a").key, NOW);
    }
    assert_eq!(order(&habits), ["Plan a", "Plan b"]);
}

#[test]
fn only_the_strongest_are_remembered() {
    let mut habits = Habits::new([1; 32]);
    let kept = item("Kept").key;
    for _ in 0..5 {
        habits.choose(&Query::new("kept"), &kept, NOW - DAY);
    }
    for n in 0..400 {
        let name = format!("Thing {n}");
        habits.choose(&Query::new(&name), &item(&name).key, NOW + n);
    }
    let value = habits.to_value();
    assert_eq!(value["uses"].as_array().unwrap().len(), 300);
    assert_eq!(value["choices"].as_array().unwrap().len(), 300);
    assert!(
        value.to_string().contains("Kept"),
        "used more than the rest"
    );
}

#[test]
fn a_new_choice_is_remembered_when_there_is_no_room() {
    let mut habits = Habits::new([1; 32]);
    for n in 0..300 {
        for _ in 0..3 {
            let name = format!("Thing {n}");
            habits.choose(&Query::new(&name), &item(&name).key, NOW);
        }
    }
    // Also when the clock went back.
    let new = item("New").key;
    habits.choose(&Query::new("new"), &new, NOW - DAY);
    let kept = habits.to_value();
    assert!(kept["uses"].to_string().contains("New"));
    assert!(kept["choices"].to_string().contains("New"));
}

#[test]
fn nothing_that_was_typed_is_kept() {
    let mut habits = Habits::new([1; 32]);
    let mut thing = item("Budget");
    thing.key.id = "7f3a".into();
    habits.choose(&Query::new("zq-secret-7731"), &thing.key, NOW);
    let kept = habits.to_value().to_string();
    assert!(
        !kept.contains("secret") && !kept.contains("Budget"),
        "{kept}"
    );
    // The same text under another person's key is another hash.
    let mut other = Habits::new([2; 32]);
    other.choose(&Query::new("zq-secret-7731"), &thing.key, NOW);
    assert_ne!(
        habits.to_value()["choices"][0][0],
        other.to_value()["choices"][0][0]
    );
}

#[test]
fn what_cannot_be_read_is_left_out() {
    assert_eq!(Habits::from_value(&json!(null)), None);
    assert_eq!(Habits::from_value(&json!({"key": "12"})), None);
    assert_eq!(Habits::from_value(&json!({"key": "é".repeat(32)})), None);
    let key = "0a".repeat(32);
    let broken = json!({
        "key": key,
        "uses": [1, [], ["docs", "a", -1, 0], ["docs", "b", 2.0, 5]],
        "choices": {"not": "a list"},
    });
    let read = Habits::from_value(&broken).unwrap();
    assert_eq!(
        read.to_value(),
        json!({"key": key, "uses": [["docs", "b", 2.0, 5]], "choices": []})
    );
}
