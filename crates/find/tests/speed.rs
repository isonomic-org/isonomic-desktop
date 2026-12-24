// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A letter typed is answered within the frame. A debug build is many times
//! slower, so this is measured in a release build only:
//! `cargo test --release -p find --test speed`.
#![cfg(not(debug_assertions))]

mod support;

use std::time::{Duration, Instant};

use find::{Habits, Here, Query};
use support::{find, item, with_words, NOW};

#[test]
fn a_thousand_things_take_under_two_milliseconds() {
    let there: Vec<_> = (0..1_000)
        .map(|n| match n % 3 {
            0 => item(&format!("Résumé and launch plan number {n}")),
            1 => item(&format!("Notes on the weekly review, part {n}")),
            _ => with_words(&format!("Page {n}"), &["dark mode", "launch"]),
        })
        .collect();
    let mut habits = Habits::new([1; 32]);
    for thing in there.iter().take(300) {
        habits.choose(&Query::new(&thing.title), &thing.key, NOW);
    }
    let fastest = ["l", "launch", "re pl", "nothing here"].map(|text| {
        let times = (0..20).map(|_| {
            let there = there.clone();
            let start = Instant::now();
            std::hint::black_box(find(text, there, &habits, &Here::default()));
            start.elapsed()
        });
        times.min().unwrap()
    });
    println!("{fastest:?}");
    assert!(fastest.iter().all(|time| *time < Duration::from_millis(2)));
}
