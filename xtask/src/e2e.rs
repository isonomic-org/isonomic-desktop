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
//! hand in the engine's layout. A relative path is taken from the directory
//! the task was started in, and the test is given the absolute one.
//!
//! The engine stops at once without its database, so the task checks for
//! it before the test rather than letting the test time out. Which tree and
//! which programs that is comes from the engine's `sidecars.json`.
//!
//! The database refuses to run as root, so the task does too.
//!
//! `cargo xtask features` builds the engine for release (a model download
//! hashes far faster) and runs `crates/shell/tests/features` instead, one
//! test at a time: each test starts its own engine.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util;

const ENGINE_BIN: &str = "isonomic-capsule";
const BUNDLE_VAR: &str = "ISONOMIC_E2E_BUNDLE";

/// Which tests run against the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suite {
    /// `engine-link`'s `real_engine`, on a debug engine.
    Link,
    /// The shell's `features`, on a release engine.
    Features,
}

impl Suite {
    fn profile(self) -> &'static str {
        match self {
            Suite::Link => "debug",
            Suite::Features => "release",
        }
    }

    /// `cargo test`'s arguments after `test`.
    fn test_args(self) -> &'static [&'static str] {
        match self {
            Suite::Link => &[
                "--package",
                "engine-link",
                "--test",
                "real_engine",
                "--",
                "--nocapture",
            ],
            Suite::Features => &[
                "--package",
                "shell",
                "--test",
                "features",
                "--",
                "--nocapture",
                "--test-threads=1",
            ],
        }
    }
}

pub fn run(suite: Suite) -> Result<(), String> {
    if running_as_root() {
        return Err(
            "run as an ordinary user: the engine's database refuses to start as root".into(),
        );
    }
    let triple = host_triple()?;
    let capsule = util::capsule_root()?;
    let database = Database::of(&capsule)?;
    let mut build = util::cargo(&capsule);
    build.args(["build", "--package", ENGINE_BIN, "--bin", ENGINE_BIN]);
    if suite == Suite::Features {
        build.arg("--release");
    }
    util::run(&mut build, "building the engine")?;
    let here = std::env::current_dir().map_err(|e| format!("the current directory: {e}"))?;
    let bundle = match staged_bundle(std::env::var_os(BUNDLE_VAR), &here) {
        Some(dir) => dir,
        None => {
            util::run(
                util::cargo(&capsule).args(["xtask", "fetch-sidecars"]),
                "fetching the engine's services",
            )?;
            capsule.join("sidecars")
        }
    };
    let unusable = database.unusable(&bundle, triple);
    if !unusable.is_empty() {
        return Err(database.not_ready(&bundle, triple, &unusable));
    }
    let engine = util::target_dir(&capsule)
        .join(suite.profile())
        .join(ENGINE_BIN);
    util::run(
        util::cargo(&util::desktop_root())
            .arg("test")
            .args(suite.test_args())
            .env("ISONOMIC_E2E_ENGINE", &engine)
            .env(BUNDLE_VAR, &bundle),
        "the tests against the engine",
    )
}

/// The services directory staged by hand, if `ISONOMIC_E2E_BUNDLE` names
/// one: `None` (so the task fetches) when it is unset or empty. The test
/// runs from another directory, so a relative path is made absolute from
/// `here`, where the task was started.
fn staged_bundle(value: Option<OsString>, here: &Path) -> Option<PathBuf> {
    let dir = value.filter(|dir| !dir.is_empty())?;
    Some(here.join(dir))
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

/// The engine's database, as its `sidecars.json` declares it: the one
/// service that names the programs kept in its tree's `bin` (`keepInBin`).
#[derive(Debug, PartialEq, Eq)]
struct Database {
    /// The tree is `<name>-<triple>/` in the services directory.
    name: String,
    /// The programs the engine runs from the tree's `bin`.
    programs: Vec<String>,
}

/// Why a program in the database's tree cannot be run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    Missing,
    Empty,
    // Only Unix marks a file as runnable.
    #[cfg_attr(not(unix), allow(dead_code))]
    NotExecutable,
}

impl Fault {
    fn says(self) -> &'static str {
        match self {
            Fault::Missing => "missing",
            Fault::Empty => "empty",
            Fault::NotExecutable => "not executable",
        }
    }
}

impl Database {
    fn of(capsule: &Path) -> Result<Database, String> {
        let path = capsule.join("sidecars.json");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Database::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn parse(manifest: &str) -> Result<Database, String> {
        let manifest: serde_json::Value =
            serde_json::from_str(manifest).map_err(|e| e.to_string())?;
        let entries = manifest["sidecars"].as_array().ok_or("no sidecars list")?;
        let mut found = entries.iter().filter_map(|entry| {
            let programs: Vec<String> = entry["keepInBin"]
                .as_array()?
                .iter()
                .filter_map(|program| program.as_str().map(str::to_string))
                .collect();
            Some(Database {
                name: entry["name"].as_str()?.to_string(),
                programs,
            })
        });
        match (found.next(), found.next()) {
            (Some(database), None) if !database.programs.is_empty() => Ok(database),
            (Some(_), None) => Err("the database's keepInBin names no program".into()),
            (None, _) => Err("no service declares keepInBin, so none is the database".into()),
            (Some(_), Some(_)) => Err("more than one service declares keepInBin".into()),
        }
    }

    fn tree(&self, triple: &str) -> String {
        format!("{}-{triple}", self.name)
    }

    /// The database programs the engine could not run from `bundle`.
    fn unusable(&self, bundle: &Path, triple: &str) -> Vec<(PathBuf, Fault)> {
        let bin = bundle.join(self.tree(triple)).join("bin");
        self.programs
            .iter()
            .map(|program| bin.join(program))
            .filter_map(|path| fault(&path).map(|fault| (path, fault)))
            .collect()
    }

    fn not_ready(&self, bundle: &Path, triple: &str, unusable: &[(PathBuf, Fault)]) -> String {
        let paths: Vec<String> = unusable
            .iter()
            .map(|(path, fault)| format!("{} ({})", path.display(), fault.says()))
            .collect();
        let programs: Vec<String> = self.programs.iter().map(|p| format!("bin/{p}")).collect();
        format!(
            "the engine cannot start: its database for {triple} is not ready in {}\n  \
             {}\n  \
             The engine's sidecars.json may declare no {} for {triple}. Copy the \
             fetched services to a directory of your own, add the database's tree there \
             as {}/ ({}, lib, share), each program executable, and set \
             {BUNDLE_VAR} to that directory.",
            bundle.display(),
            paths.join("\n  "),
            self.name,
            self.tree(triple),
            programs.join(", "),
        )
    }
}

/// What stops `path` from being run, if anything: it must be a file, hold
/// something, and (where the system has the notion) be executable.
fn fault(path: &Path) -> Option<Fault> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => meta,
        _ => return Some(Fault::Missing),
    };
    if meta.len() == 0 {
        return Some(Fault::Empty);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return Some(Fault::NotExecutable);
        }
    }
    None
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

    const TRIPLE: &str = "aarch64-unknown-linux-gnu";

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-e2e-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn database() -> Database {
        Database {
            name: "db".into(),
            programs: vec!["server".into(), "setup".into()],
        }
    }

    /// Write `bytes` as a program in `bin`, executable or not.
    fn stage(bin: &Path, program: &str, bytes: &[u8], executable: bool) {
        let path = bin.join(program);
        std::fs::write(&path, bytes).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if executable { 0o755 } else { 0o644 };
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        #[cfg(not(unix))]
        let _ = executable;
    }

    #[test]
    fn each_supported_machine_has_the_engines_folder_name() {
        assert_eq!(triple_for("aarch64", "linux"), Some(TRIPLE));
        assert_eq!(
            triple_for("x86_64", "linux"),
            Some("x86_64-unknown-linux-gnu")
        );
        assert_eq!(triple_for("x86_64", "macos"), Some("x86_64-apple-darwin"));
        assert_eq!(triple_for("aarch64", "macos"), Some("aarch64-apple-darwin"));
        assert_eq!(triple_for("riscv64", "linux"), None);
    }

    #[test]
    fn a_bundle_already_named_is_used_and_nothing_is_fetched() {
        let here = Path::new("/work/desktop");
        // Unset or empty: the task fetches the engine's own services.
        assert_eq!(staged_bundle(None, here), None);
        assert_eq!(staged_bundle(Some(OsString::new()), here), None);
        // Set: that directory, absolute, since the test runs elsewhere.
        assert_eq!(
            staged_bundle(Some("staged/bundle".into()), here),
            Some(PathBuf::from("/work/desktop/staged/bundle"))
        );
        assert_eq!(
            staged_bundle(Some("/tmp/bundle".into()), here),
            Some(PathBuf::from("/tmp/bundle"))
        );
    }

    #[test]
    fn the_database_is_the_service_that_names_its_programs() {
        let manifest = r#"{ "sidecars": [
            { "name": "proxy" },
            { "name": "runner", "install": "directory", "binaryInDir": "runner" },
            { "name": "db", "install": "directory", "keepInBin": ["server", "setup"] }
        ] }"#;
        assert_eq!(Database::parse(manifest), Ok(database()));
        assert_eq!(database().tree(TRIPLE), "db-aarch64-unknown-linux-gnu");

        let none = r#"{ "sidecars": [ { "name": "proxy" } ] }"#;
        assert!(Database::parse(none).unwrap_err().contains("keepInBin"));
        let empty = r#"{ "sidecars": [ { "name": "db", "keepInBin": [] } ] }"#;
        assert!(Database::parse(empty).unwrap_err().contains("no program"));
        let two = r#"{ "sidecars": [
            { "name": "db", "keepInBin": ["server"] },
            { "name": "other", "keepInBin": ["server"] }
        ] }"#;
        assert!(Database::parse(two).unwrap_err().contains("more than one"));
        assert!(Database::parse("{}").is_err());
    }

    #[test]
    fn a_bundle_without_this_machines_database_is_named_before_the_test() {
        let bundle = scratch("missing");
        // Another machine's tree does not count.
        let other = bundle.join("db-x86_64-unknown-linux-gnu/bin");
        std::fs::create_dir_all(&other).unwrap();
        stage(&other, "server", b"program", true);
        stage(&other, "setup", b"program", true);

        let unusable = database().unusable(&bundle, TRIPLE);
        let bin = bundle.join("db-aarch64-unknown-linux-gnu/bin");
        assert_eq!(
            unusable,
            vec![
                (bin.join("server"), Fault::Missing),
                (bin.join("setup"), Fault::Missing)
            ]
        );
        let message = database().not_ready(&bundle, TRIPLE, &unusable);
        assert!(message.contains("database for aarch64-unknown-linux-gnu"));
        // Named as the system writes the path it found missing.
        let setup = &unusable[1].0;
        assert!(setup.ends_with("db-aarch64-unknown-linux-gnu/bin/setup"));
        assert!(message.contains(&format!("{} (missing)", setup.display())));
        assert!(message.contains("no db for aarch64-unknown-linux-gnu"));
        assert!(message.contains(BUNDLE_VAR));
        std::fs::remove_dir_all(&bundle).unwrap();
    }

    #[test]
    fn a_bundle_with_both_programs_is_ready() {
        let bundle = scratch("ready");
        let bin = bundle.join("db-aarch64-unknown-linux-gnu/bin");
        std::fs::create_dir_all(&bin).unwrap();
        stage(&bin, "server", b"program", true);
        assert_eq!(
            database().unusable(&bundle, TRIPLE),
            vec![(bin.join("setup"), Fault::Missing)],
            "the second program is needed too"
        );
        stage(&bin, "setup", b"program", true);
        assert!(database().unusable(&bundle, TRIPLE).is_empty());
        std::fs::remove_dir_all(&bundle).unwrap();
    }

    #[test]
    fn an_empty_or_unrunnable_program_is_not_a_database() {
        let bundle = scratch("unrunnable");
        let bin = bundle.join("db-aarch64-unknown-linux-gnu/bin");
        std::fs::create_dir_all(&bin).unwrap();
        // A zero-byte file, even an executable one, is a failed download.
        stage(&bin, "server", b"", true);
        // A directory of that name is not a program.
        std::fs::create_dir_all(bin.join("setup")).unwrap();
        assert_eq!(
            database().unusable(&bundle, TRIPLE),
            vec![
                (bin.join("server"), Fault::Empty),
                (bin.join("setup"), Fault::Missing)
            ]
        );
        std::fs::remove_dir_all(bin.join("setup")).unwrap();
        stage(&bin, "server", b"program", true);
        stage(&bin, "setup", b"program", false);
        let unusable = database().unusable(&bundle, TRIPLE);
        #[cfg(unix)]
        {
            assert_eq!(unusable, vec![(bin.join("setup"), Fault::NotExecutable)]);
            let message = database().not_ready(&bundle, TRIPLE, &unusable);
            assert!(message.contains("bin/setup (not executable)"));
        }
        #[cfg(not(unix))]
        assert!(unusable.is_empty());
        std::fs::remove_dir_all(&bundle).unwrap();
    }
}
