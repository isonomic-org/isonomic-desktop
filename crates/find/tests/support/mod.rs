// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Things to find, for the tests.
#![allow(dead_code)]

use find::{matches, rank, Candidate, Habits, Here, ItemKey, Millis, Query, Ranked};

pub const NOW: Millis = 1_800_000_000_000;
pub const DAY: Millis = 86_400_000;

pub fn item(title: &str) -> Candidate {
    Candidate {
        key: ItemKey::new("test", title),
        title: title.into(),
        words: Vec::new(),
        home: None,
        changed: None,
    }
}

pub fn with_words(title: &str, words: &[&str]) -> Candidate {
    Candidate {
        words: words.iter().map(|word| (*word).to_owned()).collect(),
        ..item(title)
    }
}

pub fn find(text: &str, there: Vec<Candidate>, habits: &Habits, here: &Here) -> Vec<Ranked> {
    let query = Query::new(text);
    let found = there
        .into_iter()
        .filter_map(|candidate| matches(&query, &candidate).map(|found| (candidate, found)))
        .collect();
    rank(&query, found, habits, here, NOW)
}

pub fn titles(found: &[Ranked]) -> Vec<String> {
    found
        .iter()
        .map(|one| one.candidate.title.clone())
        .collect()
}
