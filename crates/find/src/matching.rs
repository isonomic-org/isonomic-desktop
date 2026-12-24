// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Whether a typed text fits a thing, and how.

use std::cmp::Reverse;
use std::ops::Range;

use crate::fold::Folded;
use crate::Candidate;

/// The longest text compared. No name is longer, and a pasted page must not
/// hold the window up.
const LONGEST: usize = 256;

/// What was typed.
#[derive(Clone, Debug)]
pub struct Query {
    letters: Vec<char>,
    /// Its words, the longest first.
    words: Vec<Vec<char>>,
}

impl Query {
    pub fn new(typed: &str) -> Self {
        let cut: String = typed.trim_start().chars().take(LONGEST).collect();
        let letters = Folded::new(&cut).letters;
        let mut words: Vec<Vec<char>> = letters
            .split(|letter| *letter == ' ')
            .filter(|word| !word.is_empty())
            .map(<[char]>::to_vec)
            .collect();
        words.sort_by_key(|word| Reverse(word.len()));
        Self { letters, words }
    }

    /// Nothing to look for was typed.
    pub fn is_empty(&self) -> bool {
        self.letters.is_empty()
    }

    pub(crate) fn letters(&self) -> &[char] {
        &self.letters
    }
}

/// How a text fits, the best last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    /// It is in another name of the thing.
    OtherName,
    /// It is somewhere in the title.
    Inside,
    /// Each word of it starts a word of the title, in any order.
    WordStarts,
    /// The title starts with it.
    Prefix,
    /// It is the title.
    Exact,
}

impl Class {
    /// One better, though never `Exact`: only the title itself is that.
    pub(crate) fn lifted(self) -> Self {
        match self {
            Self::OtherName => Self::Inside,
            Self::Inside => Self::WordStarts,
            Self::WordStarts | Self::Prefix => Self::Prefix,
            Self::Exact => Self::Exact,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub class: Class,
    /// How much of the name it is and how near its start, from 0 to 1.
    pub fine: f32,
    /// The parts of the title that match, as bytes of it, in order.
    pub bold: Vec<Range<usize>>,
}

/// How `query` fits `candidate`: by its title, or by another name if that
/// fits better. An empty query fits nothing.
pub fn matches(query: &Query, candidate: &Candidate) -> Option<Match> {
    if query.is_empty() {
        return None;
    }
    let title = Folded::new(&candidate.title);
    let by_title = fit(query, &title).map(|(class, ranges)| Match {
        class,
        fine: fine(&title, &ranges),
        bold: title.origin(ranges),
    });
    let by_word = candidate.words.iter().filter_map(|word| {
        let word = Folded::new(word);
        let (class, ranges) = fit(query, &word)?;
        let class = match class {
            Class::Exact => Class::Prefix,
            Class::Prefix => Class::WordStarts,
            _ => Class::OtherName,
        };
        Some((class, fine(&word, &ranges)))
    });
    let better = |a: &(Class, f32), b: &(Class, f32)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
    let by_word = by_word.max_by(better);
    match (by_title, by_word) {
        (Some(title), Some((class, fine))) if class > title.class => Some(Match {
            class,
            fine,
            ..title
        }),
        (Some(title), _) => Some(title),
        (None, Some((class, fine))) => Some(Match {
            class,
            fine,
            bold: Vec::new(),
        }),
        (None, None) => None,
    }
}

/// How `query` fits `name`, and the letters it fits.
fn fit(query: &Query, name: &Folded) -> Option<(Class, Vec<Range<usize>>)> {
    let text = query.letters();
    if name.letters.starts_with(text) {
        let whole = name.letters.len() == text.len();
        let class = if whole { Class::Exact } else { Class::Prefix };
        return Some((class, std::iter::once(0..text.len()).collect()));
    }
    if let Some(ranges) = word_starts(query, name) {
        return Some((Class::WordStarts, ranges));
    }
    let at = name.position(text)?;
    Some((
        Class::Inside,
        std::iter::once(at..at + text.len()).collect(),
    ))
}

/// Each word of `query` at the start of a word of `name`, no two at the same
/// one. The longest goes first: what it starts, a shorter one may start too,
/// and not the other way round.
fn word_starts(query: &Query, name: &Folded) -> Option<Vec<Range<usize>>> {
    let mut starts: Vec<usize> = name.starts().collect();
    let mut ranges = Vec::new();
    for word in &query.words {
        let found = starts
            .iter()
            .position(|&at| name.letters[at..].starts_with(word))?;
        let at = starts.remove(found);
        ranges.push(at..at + word.len());
    }
    Some(ranges)
}

/// How much of `name` is in `ranges`, and how near its start they begin.
fn fine(name: &Folded, ranges: &[Range<usize>]) -> f32 {
    let length = name.letters.len().max(1) as f32;
    let covered: usize = ranges.iter().map(|range| range.len()).sum();
    let first = ranges.iter().map(|range| range.start).min().unwrap_or(0);
    let cover = (covered as f32 / length).min(1.);
    0.7 * cover + 0.3 * (1. - first as f32 / length)
}
