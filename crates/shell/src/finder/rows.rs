// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which rows the search box shows for a text, and under which headings.

use std::collections::HashMap;
use std::ops::Range;

use find::{matches, rank, Habits, Here, ItemKey, Millis, Query};

use super::sources::{Item, Kind};

/// The most rows shown for a typed text: one key opens each.
pub(super) const MOST: usize = 9;
/// The most things opened last that are shown.
const RECENT: usize = 6;
/// The most commands offered before anything is typed.
const SUGGESTED: usize = 4;
/// The heading of the things opened last.
pub(super) const LAST_OPENED: &str = "Recent";
/// Typed first, it lists commands only.
const COMMANDS_ONLY: char = '>';

/// One row: the item it shows, by its place in the list of items, and the
/// parts of its title that match, as bytes.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub item: usize,
    pub bold: Vec<Range<usize>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Section {
    pub heading: Option<&'static str>,
    pub rows: Vec<Row>,
}

/// What the rows are chosen by, besides the text.
pub(super) struct By<'a> {
    pub habits: &'a Habits,
    /// What was opened last, newest first.
    pub recent: &'a [ItemKey],
    /// What is on screen behind the box.
    pub on_screen: &'a ItemKey,
    /// The app on screen.
    pub here: &'a Here,
    pub now: Millis,
}

/// What is looked for with `typed`.
pub(super) fn query(typed: &str) -> Query {
    let typed = typed.trim_start();
    Query::new(typed.strip_prefix(COMMANDS_ONLY).unwrap_or(typed))
}

/// The rows for `typed`. No section is empty.
pub(super) fn sections(items: &[Item], typed: &str, by: &By<'_>) -> Vec<Section> {
    let sections = match typed.trim_start().strip_prefix(COMMANDS_ONLY) {
        Some(rest) if Query::new(rest).is_empty() => {
            vec![listed("Commands", items, usize::MAX, |item| {
                item.kind == Kind::Command
            })]
        }
        Some(rest) => vec![best(items, rest, by, |item| item.kind == Kind::Command)],
        None if Query::new(typed).is_empty() => vec![
            recent(items, by),
            listed("Apps", items, usize::MAX, |item| item.kind == Kind::App),
            listed("Suggested", items, SUGGESTED, |item| item.suggested),
        ],
        None => vec![best(items, typed, by, |_| true)],
    };
    sections
        .into_iter()
        .filter(|section| !section.rows.is_empty())
        .collect()
}

/// What was opened last and is still there, but not what is on screen.
fn recent(items: &[Item], by: &By<'_>) -> Section {
    let there = by.recent.iter().filter(|key| *key != by.on_screen);
    let there = there.filter_map(|key| items.iter().position(|item| item.candidate.key == *key));
    let rows = there.take(RECENT).map(|item| Row {
        item,
        bold: Vec::new(),
    });
    Section {
        heading: Some(LAST_OPENED),
        rows: rows.collect(),
    }
}

fn listed(
    heading: &'static str,
    items: &[Item],
    most: usize,
    wanted: impl Fn(&Item) -> bool,
) -> Section {
    let rows = items.iter().enumerate().filter(|(_, item)| wanted(item));
    let rows = rows.take(most).map(|(item, _)| Row {
        item,
        bold: Vec::new(),
    });
    Section {
        heading: Some(heading),
        rows: rows.collect(),
    }
}

/// The best matches in one list, whatever they are. What is on screen
/// already comes last: nobody searches for where they are.
fn best(items: &[Item], typed: &str, by: &By<'_>, wanted: impl Fn(&Item) -> bool) -> Section {
    let query = Query::new(typed);
    let mut places = HashMap::new();
    let mut found = Vec::new();
    for (at, item) in items.iter().enumerate().filter(|(_, item)| wanted(item)) {
        if let Some(fits) = matches(&query, &item.candidate) {
            places.insert(&item.candidate.key, at);
            found.push((item.candidate.clone(), fits));
        }
    }
    let mut ranked = rank(&query, found, by.habits, by.here, by.now);
    let here = ranked
        .iter()
        .position(|row| row.candidate.key == *by.on_screen);
    let here = here.map(|at| ranked.remove(at));
    ranked.truncate(MOST - usize::from(here.is_some()));
    ranked.extend(here);
    let rows = ranked.into_iter().filter_map(|row| {
        Some(Row {
            item: *places.get(&row.candidate.key)?,
            bold: row.found.bold,
        })
    });
    Section {
        heading: None,
        rows: rows.collect(),
    }
}
