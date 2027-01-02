// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The apps a build adds from outside this repository. Here there are none,
//! so a checkout builds with nothing but the repositories it pins.
//!
//! An app lives in its own repository. `cargo xtask with-apps` builds the
//! window with the apps a list outside this repository names: in a clone of
//! its own it writes this file and `Cargo.toml` with them, and `usage.txt`,
//! which says why macOS is asked for the microphone or for speech
//! recognition (`xtask/src/added.rs`). The window asks for these three
//! functions and nothing else, and an app named in the shell's `LINEUP`
//! takes its place there. The tests beside this file try whatever apps
//! there are.

use isonomic_app::Registration;
use reports::panic::AppCrate;

/// The apps, ready for the window.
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
