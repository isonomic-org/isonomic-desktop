// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's features end to end against the real engine and its
//! bundled services, through the window's own crates and the SDK. The
//! feature list and what each test covers are in
//! `docs/architecture/verification/feature-coverage.md`.
//!
//! Skipped unless `ISONOMIC_E2E_ENGINE` names the engine binary and
//! `ISONOMIC_E2E_BUNDLE` its services directory; `cargo xtask features`
//! sets both. Each test runs its own engine on a new scratch Capsule, one
//! at a time. Every check prints `[feature] check: PASS`, `FAIL`, `KNOWN`
//! (an open issue, named) or `SKIP` (and why). More is run with:
//!
//! - `ISONOMIC_E2E_MODELS`: which catalogue entries to download, ask and
//!   remove (`models.rs`).
//! - `ISONOMIC_E2E_NETWORK=1`: the connector rows that reach the internet;
//!   `ISONOMIC_E2E_TOKEN_<KEY>` a real token for a token row
//!   (`connectors.rs`).
//! - `ISONOMIC_E2E_STRICT=1`: a known failure fails its test too.
//! - `ISONOMIC_E2E_LOGS=<dir>`: each Capsule's logs are copied there.
//! - `ISONOMIC_E2E_SHOW_PARTS=1`: each part of a Chat reply prints its
//!   kind, to see which parts a model writes (`models.rs`).

mod apps;
mod connectors;
mod core;
mod identity;
mod models;
mod rig;
