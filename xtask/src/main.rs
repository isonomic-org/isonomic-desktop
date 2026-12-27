// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Build tasks for the window repo.
//!
//! ```text
//! cargo xtask bundle [--host-only] [--example-app] [--sign-dry-run] [--check-build]
//!     Build dist/Isonomic.app: the window, the engine and PostgreSQL, as one
//!     universal (Intel + Apple Silicon) app, ad-hoc signed. macOS only.
//!
//! cargo xtask report [--host-only] [--no-build]
//!     Build, start the engine against a scratch Capsule, run the Milestone 0
//!     gate, and print one block to paste back.
//!
//! cargo xtask release [--sign]
//!     The release folder: the universal app in a disk image, its SHA-256,
//!     a JSON manifest and the first-open note. macOS only. With --sign,
//!     signed with the Developer ID in the keychain, and notarized when
//!     ISONOMIC_NOTARY_PROFILE is set.
//!
//! cargo xtask with-apps <list> <work folder> [--test-version] [--prepare | --sign]
//!     The same release with apps from other repositories in it, each at the
//!     commit a list outside this repository names. With --prepare, all of
//!     it but the build.
//!
//! `bundle`, `release` and `with-apps` take `--test-version`: Isonomic Test,
//! which signs in with test accounts (`edition`). Never a download.
//!
//! cargo xtask update-feed <folder>... [--base-url <url>] [--out <folder>]
//!     The update feed (`updates.json`) from the release manifests in the
//!     folders, signed when `ISONOMIC_UPDATE_SIGNING_KEY` is set.
//!
//! cargo xtask update-key <file>
//!     A new signing key in <file>; prints its public key.
//!
//! cargo xtask self-check --models <dir>
//!     The acceptance check for a built app: the window drives itself
//!     through first run, a Chat turn, stop and continue, and a link.
//!
//! cargo xtask e2e
//!     Build the engine, fetch its services, and run the window's engine
//!     link against it in a scratch Capsule. Not as root. With
//!     `ISONOMIC_E2E_BUNDLE` set, that directory holds the services and
//!     nothing is fetched.
//!
//! cargo xtask features
//!     The same engine, built for release, and the window's feature tests
//!     (`crates/shell/tests/features`) against it, one engine at a time.
//!     `ISONOMIC_E2E_MODELS`, `ISONOMIC_E2E_NETWORK` and
//!     `ISONOMIC_E2E_TOKEN_<KEY>` choose what more runs.
//! ```
//!
//! The engine repo must be cloned next to this one (`../isonomic-capsule`),
//! like the SDK (`../isonomic-sdk`).

mod added;
mod added_apps;
mod bundle;
#[cfg(all(test, unix))]
mod check_script;
// The CI scripts' tests run shell stand-ins, the Unix way.
#[cfg(all(test, unix))]
mod ci_scripts;
mod developer_id;
mod dist;
mod e2e;
mod edition;
mod engine_app;
// The engine gate signals and inspects processes the Unix way.
#[cfg(unix)]
mod gate;
mod macho;
#[cfg(unix)]
mod procs;
mod profile;
#[cfg(all(test, unix))]
mod qa_plan;
mod release;
#[cfg(unix)]
mod report;
mod selfcheck;
mod sidecars;
mod update_feed;
mod util;
mod with_apps;

use std::process::ExitCode;

const USAGE: &str = "usage:
  cargo xtask bundle [--host-only] [--example-app] [--sign-dry-run] [--check-build] [--test-version]
  cargo xtask report [--host-only] [--no-build]
  cargo xtask release [--sign] [--test-version]
  cargo xtask with-apps <list> <work folder> [--test-version] [--prepare | --sign]
  cargo xtask update-feed <folder>... [--base-url <url>] [--out <folder>]
  cargo xtask update-key <file>
  cargo xtask e2e
  cargo xtask features
  cargo xtask self-check --models <dir> [--capsule <dir>] [--prompt <text>] [--full]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().any(|arg| arg == name);
    let result = match args.first().map(String::as_str) {
        Some("bundle") => bundle::run(&bundle::Options {
            host_only: flag("--host-only"),
            example_app: flag("--example-app"),
            sign_dry_run: flag("--sign-dry-run"),
            check_build: flag("--check-build"),
            edition: edition::Edition::of(flag("--test-version")),
        })
        .map(|built| built.print()),
        Some("e2e") => e2e::run(e2e::Suite::Link),
        Some("features") => e2e::run(e2e::Suite::Features),
        Some("release") => dist::run(edition::Edition::of(flag("--test-version")), flag("--sign")),
        Some("with-apps") => {
            with_apps::Options::parse(&args[1..]).and_then(|o| with_apps::build(&o))
        }
        Some("update-feed") => {
            update_feed::Options::parse(&args[1..]).and_then(|o| update_feed::run(&o))
        }
        Some("update-key") => update_feed::run_new_key(&args[1..]),
        Some("self-check") => {
            selfcheck::Options::parse(&args[1..]).and_then(|o| selfcheck::run(&o))
        }
        #[cfg(unix)]
        Some("report") => report::run(&report::Options {
            host_only: flag("--host-only"),
            build: !flag("--no-build"),
        }),
        #[cfg(not(unix))]
        Some("report") => Err("cargo xtask report runs on macOS and Linux".to_string()),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
