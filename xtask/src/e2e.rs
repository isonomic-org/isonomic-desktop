// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `cargo xtask e2e`: the window's engine link against the real engine.
//!
//! Builds the engine from `../isonomic-capsule`, fetches its bundled
//! services for this machine (the engine's own `fetch-sidecars`), then runs
//! `crates/engine-link/tests/real_engine.rs` with the engine and the
//! services directory named in `ISONOMIC_E2E_ENGINE` and
//! `ISONOMIC_E2E_BUNDLE`. Each run uses a fresh scratch Capsule.
//!
//! When `ISONOMIC_E2E_BUNDLE` is already set, that directory is the services
//! directory and nothing is fetched: for a machine the engine's
//! `sidecars.json` declares no database for, with the database staged by
//! hand in the engine's layout.
//!
//! The engine stops at once without its database, so the task checks for
//! it before the test rather than letting the test time out.
//!
//! The database refuses to run as root, so the task does too.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util;

const ENGINE_BIN: &str = "isonomic-capsule";
const BUNDLE_VAR: &str = "ISONOMIC_E2E_BUNDLE";
/// The programs the engine runs from its database's tree.
const DATABASE_PROGRAMS: [&str; 2] = ["postgres", "initdb"];

pub fn run() -> Result<(), String> {
    if running_as_root() {
        return Err(
            "run as an ordinary user: the engine's database refuses to start as root".into(),
        );
    }
    let triple = host_triple()?;
    let capsule = util::capsule_root()?;
    util::run(
        util::cargo(&capsule).args(["build", "--package", ENGINE_BIN, "--bin", ENGINE_BIN]),
        "building the engine",
    )?;
    let bundle = match std::env::var_os(BUNDLE_VAR).filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => {
            util::run(
                util::cargo(&capsule).args(["xtask", "fetch-sidecars"]),
                "fetching the engine's services",
            )?;
            capsule.join("sidecars")
        }
    };
    let missing = missing_database(&bundle, triple);
    if !missing.is_empty() {
        return Err(no_database(&bundle, triple, &missing));
    }
    let engine = util::target_dir(&capsule).join("debug").join(ENGINE_BIN);
    util::run(
        util::cargo(&util::desktop_root())
            .args([
                "test",
                "--package",
                "engine-link",
                "--test",
                "real_engine",
                "--",
                "--nocapture",
            ])
            .env("ISONOMIC_E2E_ENGINE", &engine)
            .env(BUNDLE_VAR, &bundle),
        "the end-to-end test",
    )
}

/// This machine's target, as the engine names its services' folders.
fn host_triple() -> Result<&'static str, String> {
    triple_for(std::env::consts::ARCH, std::env::consts::OS).ok_or_else(|| {
        format!(
            "the engine has no services for {} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    })
}

fn triple_for(arch: &str, os: &str) -> Option<&'static str> {
    match (arch, os) {
        ("x86_64", "linux") => Some("x86_64-unknown-linux-gnu"),
        ("aarch64", "linux") => Some("aarch64-unknown-linux-gnu"),
        ("x86_64", "macos") => Some("x86_64-apple-darwin"),
        ("aarch64", "macos") => Some("aarch64-apple-darwin"),
        _ => None,
    }
}

/// The database programs the engine would look for and not find.
fn missing_database(bundle: &Path, triple: &str) -> Vec<PathBuf> {
    let bin = bundle.join(format!("postgres-{triple}")).join("bin");
    DATABASE_PROGRAMS
        .iter()
        .map(|program| bin.join(program))
        .filter(|path| !path.is_file())
        .collect()
}

fn no_database(bundle: &Path, triple: &str, missing: &[PathBuf]) -> String {
    let paths: Vec<String> = missing.iter().map(|p| p.display().to_string()).collect();
    format!(
        "the engine cannot start: its database for {triple} is not in {}\n  \
         missing: {}\n  \
         The engine's sidecars.json may declare no postgres for {triple}. Copy the \
         fetched services to a directory of your own, add the database's tree there \
         as postgres-{triple}/ (bin/postgres, bin/initdb, lib, share), and set \
         {BUNDLE_VAR} to that directory.",
        bundle.display(),
        paths.join(", "),
    )
}

fn running_as_root() -> bool {
    Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .is_some_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "0")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-e2e-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn each_supported_machine_has_the_engines_folder_name() {
        assert_eq!(
            triple_for("aarch64", "linux"),
            Some("aarch64-unknown-linux-gnu")
        );
        assert_eq!(
            triple_for("x86_64", "linux"),
            Some("x86_64-unknown-linux-gnu")
        );
        assert_eq!(triple_for("x86_64", "macos"), Some("x86_64-apple-darwin"));
        assert_eq!(triple_for("aarch64", "macos"), Some("aarch64-apple-darwin"));
        assert_eq!(triple_for("riscv64", "linux"), None);
    }

    #[test]
    fn a_bundle_without_this_machines_database_is_named_before_the_test() {
        let bundle = scratch("missing");
        // Another machine's tree does not count.
        let other = bundle.join("postgres-x86_64-unknown-linux-gnu/bin");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("postgres"), b"").unwrap();
        std::fs::write(other.join("initdb"), b"").unwrap();

        let triple = "aarch64-unknown-linux-gnu";
        let missing = missing_database(&bundle, triple);
        assert_eq!(missing.len(), 2);
        let message = no_database(&bundle, triple, &missing);
        assert!(message.contains("database for aarch64-unknown-linux-gnu"));
        assert!(message.contains("postgres-aarch64-unknown-linux-gnu/bin/initdb"));
        assert!(message.contains(BUNDLE_VAR));
        std::fs::remove_dir_all(&bundle).unwrap();
    }

    #[test]
    fn a_bundle_with_both_programs_is_ready() {
        let bundle = scratch("ready");
        let bin = bundle.join("postgres-aarch64-unknown-linux-gnu/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("postgres"), b"").unwrap();
        assert_eq!(
            missing_database(&bundle, "aarch64-unknown-linux-gnu"),
            vec![bin.join("initdb")],
            "initdb is needed too"
        );
        std::fs::write(bin.join("initdb"), b"").unwrap();
        assert!(missing_database(&bundle, "aarch64-unknown-linux-gnu").is_empty());
        std::fs::remove_dir_all(&bundle).unwrap();
    }
}
