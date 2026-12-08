// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Problem and crash reports.
//!
//! A report is one small JSON document, format 1, written to the Capsule's
//! `reports/pending/`. This crate captures and keeps reports, and [`send`]
//! posts a kept one to the URL a build was compiled with; a build without
//! `ISONOMIC_REPORTS_URL` sends nothing.
//!
//! - The format and what never goes in a report come from the SDK's
//!   `isonomic-reports`, shared with the engine, and are re-exported here.
//! - [`store::Store`]: pending reports and their retention.
//! - [`settings`]: the "Problem reports" setting; [`kept::Kept`]: both, for the notice.
//! - [`guard::LaunchGuard`]: the crash-loop guard.
//! - [`log::WindowLog`]: the window's own log, whose tail a report carries.
//! - [`panic`]: the panic hook; [`watchdog`]: hangs.

pub mod guard;
pub mod kept;
pub mod log;
pub mod panic;
pub mod send;
pub mod settings;
pub mod store;
pub mod watchdog;

pub use isonomic_reports::{
    backtrace, filter, scrub, Build, Component, Kind, Report, System, FORMAT, LOG_LINES,
};
