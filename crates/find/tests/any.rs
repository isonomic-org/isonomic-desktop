// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What holds for any text, any titles and any habits.

mod support;

use find::{matches, Habits, Here, ItemKey, Query};
use proptest::prelude::*;
use support::{find, item, DAY, NOW};

/// A little of everything: plain words that often match, and any letters.
fn text() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => "[abAB é-]{0,8}",
        1 => any::<String>(),
        1 => "\\PC{0,12}",
    ]
}

proptest! {
    #[test]
    fn the_order_is_the_same_whatever_came_first(
        typed in text(),
        names in prop::collection::btree_set(text(), 0..12),
        edits in prop::collection::vec(prop::option::of(-9i64..90), 12),
        chosen in prop::collection::vec((text(), 0usize..12), 0..6),
        turn in 0usize..12,
    ) {
        let there: Vec<_> = names
            .iter()
            .zip(edits)
            .map(|(title, days)| {
                let mut item = item(title);
                item.changed = days.map(|days| NOW - days * DAY);
                item
            })
            .collect();
        let mut habits = Habits::new([3; 32]);
        for (text, at) in &chosen {
            if let Some(item) = there.get(*at) {
                habits.choose(&Query::new(text), &item.key, NOW);
            }
        }
        let mut turned = there.clone();
        turned.reverse();
        let by = turn % turned.len().max(1);
        turned.rotate_left(by);
        let here = Here::default();
        prop_assert_eq!(
            find(&typed, there, &habits, &here),
            find(&typed, turned, &habits, &here)
        );
    }

    #[test]
    fn what_is_marked_is_really_there(typed in text(), title in text()) {
        if let Some(found) = matches(&Query::new(&typed), &item(&title)) {
            prop_assert!((0. ..=1.).contains(&found.fine), "{}", found.fine);
            prop_assert!(!found.bold.is_empty());
            let mut end = 0;
            for part in found.bold {
                prop_assert!(part.start >= end && part.end > part.start);
                prop_assert!(title.get(part.clone()).is_some());
                end = part.end;
            }
        }
    }

    #[test]
    fn a_title_finds_itself(title in text()) {
        let query = Query::new(&title);
        // A longer text is cut.
        if !query.is_empty() && title.chars().count() <= 256 {
            let found = matches(&query, &item(&title));
            prop_assert_eq!(found.map(|found| found.class), Some(find::Class::Exact));
        }
    }

    #[test]
    fn what_is_kept_reads_back_the_same(
        chosen in prop::collection::vec((text(), text(), 0i64..90), 0..20),
    ) {
        let mut habits = Habits::new([9; 32]);
        for (text, id, days) in &chosen {
            habits.choose(&Query::new(text), &ItemKey::new("docs", id), NOW - days * DAY);
        }
        prop_assert_eq!(Habits::from_value(&habits.to_value()), Some(habits));
    }
}

#[test]
fn a_page_pasted_into_the_field_does_no_harm() {
    for text in [
        "x".repeat(2_000_000),
        " ".repeat(2_000_000),
        "é ".repeat(5_000),
    ] {
        assert!(matches(&Query::new(&text), &item("Launch plan")).is_none());
    }
}
