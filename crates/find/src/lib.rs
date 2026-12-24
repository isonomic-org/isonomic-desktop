// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a typed text finds among the names of things, and in which order.
//!
//! [`matches()`] says whether and how well one [`Candidate`] fits a [`Query`];
//! [`rank`] puts those that fit in order, with what this person tends to
//! choose ([`Habits`]). There is no window, no disk and no clock here: the
//! caller passes the time in and keeps what is to be kept.

mod fold;
mod habits;
mod matching;
mod rank;

pub use habits::Habits;
pub use matching::{matches, Class, Match, Query};
pub use rank::{rank, Here, Ranked};

/// A time, in milliseconds since 1970.
pub type Millis = i64;

/// Which thing it is: where it comes from, and its id there.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemKey {
    pub source: String,
    pub id: String,
}

impl ItemKey {
    pub fn new(source: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            id: id.into(),
        }
    }
}

/// Something that can be found.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub key: ItemKey,
    pub title: String,
    /// Other names it goes by: "dark mode" for Appearance.
    pub words: Vec<String>,
    /// The app it belongs to, by its id.
    pub home: Option<String>,
    /// When it was last edited, for a thing that is edited.
    pub changed: Option<Millis>,
}
