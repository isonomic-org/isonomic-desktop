// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Cargo profiles a bundle is built with, and where each one's programs
//! land. The window's automation port compiles only where debug assertions
//! are on: the check build has a profile that keeps them, and a release is
//! always built with Cargo's own, which has them off.

use std::path::{Path, PathBuf};

use crate::util;

/// Cargo's optimised profile.
pub const RELEASE: &str = "release";
/// The same with debug assertions on: `[profile.check-build]`.
pub const CHECK_BUILD: &str = "check-build";

/// The profile the window is built with.
pub fn window(check_build: bool) -> &'static str {
    if check_build {
        CHECK_BUILD
    } else {
        RELEASE
    }
}

/// Where `profile` puts the program `name` for `target`.
pub fn built(repo: &Path, target: &str, profile: &str, name: &str) -> PathBuf {
    util::target_dir(repo).join(target).join(profile).join(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(path: &str) -> String {
        std::fs::read_to_string(util::desktop_root().join(path)).expect(path)
    }

    /// The lines of `table` in a manifest, comments left out.
    fn table<'a>(manifest: &'a str, table: &str) -> Vec<&'a str> {
        manifest
            .lines()
            .skip_while(|line| line.trim() != table)
            .skip(1)
            .take_while(|line| !line.starts_with('['))
            .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
            .collect()
    }

    #[test]
    fn only_the_check_build_keeps_debug_assertions() {
        assert_eq!(window(false), "release");
        assert_eq!(window(true), "check-build");
        let root = read("Cargo.toml");
        assert_eq!(
            table(&root, "[profile.check-build]"),
            ["inherits = \"release\"", "debug-assertions = true"]
        );
        assert!(
            table(&root, "[profile.release]").is_empty(),
            "the release profile stays Cargo's own, with debug assertions off"
        );
    }

    /// The port is a feature of `ui`, and one thing in a shipped crate asks
    /// for it: the window's `check-build` feature, which nothing turns on by
    /// itself.
    #[test]
    fn only_the_check_build_turns_the_automation_port_on() {
        let window = read("bin/isonomic-desktop/Cargo.toml");
        let features = table(&window, "[features]");
        assert!(features.iter().all(|line| !line.starts_with("default")));
        for line in &features {
            assert_eq!(
                line.contains("ui/automation"),
                line.starts_with("check-build ="),
                "{line}"
            );
        }
        for krate in [
            "bin/isonomic-desktop",
            "crates/shell",
            "crates/engine-link",
            "crates/reports",
            "crates/updates",
            "crates/device3d",
            "crates/more-apps",
            "crates/ui",
        ] {
            let manifest = read(&format!("{krate}/Cargo.toml"));
            let shipped = manifest.split("[dev-dependencies]").next().unwrap();
            for line in table(shipped, "[dependencies]") {
                assert!(!line.contains("automation"), "{krate}: {line}");
            }
        }
    }
}
