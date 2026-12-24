// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The apps a build adds from outside this repository. Here there are none,
//! so a checkout builds with nothing but the repositories it pins.
//!
//! A build that has more puts its own crate in this folder first, with the
//! same package name and these three functions. The window asks for nothing
//! else, and an app named in the shell's `LINEUP` takes its place there.
//! An app that asks for the microphone or for speech recognition brings
//! `usage.txt` beside this crate's `Cargo.toml`; the bundle takes its
//! sentences (`xtask/src/added.rs`).
//!
//! ```ignore
//! use isonomic_app::{App as _, Registration};
//! use reports::panic::AppCrate;
//!
//! pub fn apps() -> Vec<Registration> {
//!     vec![isonomic_app::register::<notes::Notes>()]
//! }
//!
//! pub fn app_crates() -> Vec<AppCrate> {
//!     let notes = notes::Notes::manifest();
//!     vec![AppCrate {
//!         prefix: reports::panic::crate_of::<notes::Notes>(),
//!         id: notes.id,
//!         version: notes.version,
//!     }]
//! }
//!
//! // Notes sends reminders, so it runs before its tab is first opened.
//! pub fn at_start() -> Vec<String> {
//!     vec![notes::Notes::manifest().id]
//! }
//! ```

use isonomic_app::Registration;
use reports::panic::AppCrate;

/// The apps, ready for the rail.
pub fn apps() -> Vec<Registration> {
    Vec::new()
}

/// The crates they are built from, so a crash can be blamed on its app.
pub fn app_crates() -> Vec<AppCrate> {
    Vec::new()
}

/// The ids of the apps the window builds as it opens, not at the first
/// click: those with work of their own to do, such as a schedule.
pub fn at_start() -> Vec<String> {
    Vec::new()
}
