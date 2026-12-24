// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The order of what was found.

use std::cmp::Ordering;

use crate::{Candidate, Class, Habits, ItemKey, Match, Millis, Query};

const DAY: f64 = 86_400_000.;
/// An edit counts half as much after this many days.
const FRESH_DAYS: f64 = 14.;

/// Where the person is.
#[derive(Clone, Debug, Default)]
pub struct Here {
    /// The id of the app on screen.
    pub app: Option<String>,
}

/// Something found, in its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Ranked {
    pub candidate: Candidate,
    pub found: Match,
}

/// Put `found` in order, the best first.
///
/// A title that is the text comes first; then what was chosen for this very
/// text before; then the rest by how they fit. A choice made for the start
/// of this text lifts its item by one class. Among equals the order comes
/// from how well the text fits, habit, the app on screen and the last edit.
pub fn rank(
    query: &Query,
    found: Vec<(Candidate, Match)>,
    habits: &Habits,
    here: &Here,
    now: Millis,
) -> Vec<Ranked> {
    let chosen = habits.chosen_for(query);
    let lifted: Vec<&ItemKey> = habits.chosen_for_starts_of(query);
    let mut placed: Vec<(Place, Ranked)> = found
        .into_iter()
        .map(|(candidate, found)| {
            let class = if lifted.contains(&&candidate.key) {
                found.class.lifted()
            } else {
                found.class
            };
            let at_home = candidate.home.is_some() && candidate.home == here.app;
            let score = 0.5 * f64::from(found.fine)
                + 0.3 * habits.strength(&candidate.key, now)
                + 0.1 * f64::from(u8::from(at_home))
                + 0.1 * fresh(candidate.changed, now);
            let place = Place {
                exact: class == Class::Exact,
                chosen: chosen == Some(&candidate.key),
                class,
                score,
            };
            (place, Ranked { candidate, found })
        })
        .collect();
    placed.sort_by(|(a, one), (b, other)| {
        b.cmp(a)
            .then_with(|| other.candidate.changed.cmp(&one.candidate.changed))
            .then_with(|| one.candidate.title.cmp(&other.candidate.title))
            .then_with(|| one.candidate.key.cmp(&other.candidate.key))
    });
    placed.into_iter().map(|(_, ranked)| ranked).collect()
}

struct Place {
    exact: bool,
    chosen: bool,
    class: Class,
    score: f64,
}

impl Place {
    fn cmp(&self, other: &Self) -> Ordering {
        self.exact
            .cmp(&other.exact)
            .then(self.chosen.cmp(&other.chosen))
            .then(self.class.cmp(&other.class))
            .then(self.score.total_cmp(&other.score))
    }
}

/// 1 for a thing edited now, half that two weeks later. A thing that is
/// never edited, such as an app, is always as good as new.
fn fresh(changed: Option<Millis>, now: Millis) -> f64 {
    changed.map_or(1., |changed| {
        let days = now.saturating_sub(changed).max(0) as f64 / DAY;
        0.5f64.powf(days / FRESH_DAYS)
    })
}
