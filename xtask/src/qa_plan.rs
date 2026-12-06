// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The desktop QA plan (`qa/ci/plan.sh`, `qa/ci/plan.py`) and the shape of
//! its workflow: which packages a change tests, on which machines, and that
//! the workflow starts only nightly or by hand. The plan runs here against a
//! stand-in for the `git` command, so the result does not depend on this
//! checkout's branches.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::util;

/// A stand-in for `git diff --name-only`: the files a branch changed, and
/// only when it is asked to compare with the base branch.
const GIT: &str = r#"#!/bin/sh
case "$*" in
*"diff --name-only origin/$FAKE_BASE...HEAD") printf '%s\n' "$FAKE_FILES" ;;
*) echo "unexpected: $*" >&2; exit 8 ;;
esac
"#;

/// Three machines, as the repository variable lists them.
const MACHINES: &str = r#"[
  {"name": "one", "os": "linux", "labels": ["qa", "one"]},
  {"name": "two", "os": "macos", "labels": ["qa", "two"]},
  {"name": "three", "os": "windows", "labels": ["qa", "three"]}
]"#;

fn script(name: &str) -> PathBuf {
    util::desktop_root().join("qa/ci").join(name)
}

/// Whether the plan can run here. Linux always has to; another system
/// without Python says so and skips.
fn python() -> bool {
    let found = Command::new("python3")
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success());
    assert!(
        found || !cfg!(target_os = "linux"),
        "python3 is needed for the plan"
    );
    if !found {
        eprintln!("skipped: no python3 here");
    }
    found
}

/// `plan.py changed` for these paths.
fn changed(paths: &[&str]) -> String {
    use std::io::Write as _;
    let mut child = Command::new("python3")
        .arg("-I")
        .arg(script("plan.py"))
        .arg("changed")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(paths.join("\n").as_bytes()).unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// One run of `plan.sh`: its outputs by name, or `None` when it refused.
struct Plan<'a> {
    event: &'a str,
    /// The files the branch changed against its base.
    files: &'a [&'a str],
    base: Option<&'a str>,
    packages: &'a str,
    hosted: bool,
    machines: &'a str,
}

impl Default for Plan<'_> {
    fn default() -> Self {
        Self {
            event: "workflow_dispatch",
            files: &[],
            base: None,
            packages: "",
            hosted: false,
            machines: MACHINES,
        }
    }
}

impl Plan<'_> {
    fn run(&self) -> Option<BTreeMap<String, String>> {
        use std::os::unix::fs::PermissionsExt as _;
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("xtask-qa-plan-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let git = dir.join("git");
        std::fs::write(&git, GIT).unwrap();
        std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        let mut command = Command::new("bash");
        command
            .arg(script("plan.sh"))
            .env("PATH", format!("{}:{path}", dir.display()))
            .env("GITHUB_RUN_ID", "42")
            .env("GITHUB_RUN_ATTEMPT", "2")
            .env("ISONOMIC_QA_EVENT", self.event)
            .env("ISONOMIC_QA_PACKAGES", self.packages)
            .env("ISONOMIC_QA_HOSTED", self.hosted.to_string())
            .env("ISONOMIC_QA_MACHINES", self.machines)
            .env("FAKE_FILES", self.files.join("\n"))
            .env("FAKE_BASE", self.base.unwrap_or("main"))
            .env_remove("ISONOMIC_QA_BASE");
        if let Some(base) = self.base {
            command.env("ISONOMIC_QA_BASE", base);
        }
        let out = command.output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8(out.stdout).unwrap();
        Some(
            text.lines()
                .filter_map(|line| line.split_once('='))
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        )
    }
}

/// The names of the machines in a plan's `machines` output.
fn names(plan: &BTreeMap<String, String>) -> Vec<String> {
    let machines: serde_json::Value = serde_json::from_str(&plan["machines"]).unwrap();
    machines
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_change_tests_the_packages_it_touches() {
    if !python() {
        return;
    }
    assert_eq!(changed(&["crates/shell/src/lib.rs"]), "shell");
    assert_eq!(
        changed(&[
            "crates/ui/src/tokens.rs",
            "xtask/src/main.rs",
            "crates/ui/src/theme.rs",
            "bin/isonomic-desktop/src/main.rs",
        ]),
        "desktop-ui xtask isonomic-desktop"
    );
    // Docs alone start nothing, inside a package or outside one.
    assert_eq!(
        changed(&["docs/PROGRESS.md", "crates/shell/README.md", "README.md"]),
        ""
    );
    // A shared file, or the QA set-up itself, tests the workspace.
    for shared in [
        "Cargo.lock",
        "Cargo.toml",
        "SDK_REF",
        "CHAT_REF",
        "assets/icon.png",
        "qa/ci/run.sh",
        ".github/workflows/desktop-qa.yml",
        ".github/actions/siblings/action.yml",
    ] {
        assert_eq!(
            changed(&["crates/shell/src/lib.rs", shared]),
            "all",
            "{shared}"
        );
    }
}

#[test]
fn a_branch_tests_the_packages_it_changed() {
    if !python() {
        return;
    }
    let plan = Plan {
        packages: "changed",
        files: &["crates/engine-link/src/lib.rs", "docs/PROGRESS.md"],
        ..Plan::default()
    }
    .run()
    .unwrap();
    assert_eq!(plan["run"], "true");
    assert_eq!(plan["packages"], "engine-link");
    assert_eq!(plan["hosted"], "[]");
    assert_eq!(names(&plan), ["one", "two", "three"]);
    assert_eq!(plan["prefix"].split_once('/').unwrap().1, "42-2");

    // Docs alone, or no change at all, run nothing.
    for files in [&["docs/PROGRESS.md"][..], &[]] {
        let none = Plan {
            packages: "changed",
            files,
            ..Plan::default()
        };
        assert_eq!(none.run().unwrap()["run"], "false");
    }
    // A change to the QA set-up tests the workspace.
    let setup = Plan {
        packages: "changed",
        files: &["qa/ci/plan.sh", "crates/shell/src/lib.rs"],
        base: Some("release"),
        ..Plan::default()
    }
    .run()
    .unwrap();
    assert_eq!(setup["run"], "true");
    assert_eq!(setup["packages"], "all");
    // Nightly, "changed" means nothing: the workspace.
    let nightly = Plan {
        event: "schedule",
        packages: "changed",
        ..Plan::default()
    };
    assert_eq!(nightly.run().unwrap()["packages"], "all");
}

#[test]
fn githubs_machines_stand_in_only_for_a_system_with_no_machine() {
    if !python() {
        return;
    }
    let nightly = Plan {
        event: "schedule",
        ..Plan::default()
    }
    .run()
    .unwrap();
    assert_eq!(nightly["run"], "true");
    assert_eq!(nightly["packages"], "all");
    assert_eq!(nightly["hosted"], "[]");
    assert_eq!(names(&nightly), ["one", "two", "three"]);

    // No machine listed, or the variable not set at all: both of GitHub's.
    for machines in ["", "[]"] {
        let none = Plan {
            event: "schedule",
            machines,
            ..Plan::default()
        }
        .run()
        .unwrap();
        assert_eq!(none["hosted"], r#"["ubuntu-latest","windows-latest"]"#);
        assert_eq!(none["machines"], "[]");
    }
    let mac_only = Plan {
        event: "schedule",
        machines: r#"[{"name": "two", "os": "macos", "labels": ["two"]}]"#,
        ..Plan::default()
    }
    .run()
    .unwrap();
    assert_eq!(mac_only["hosted"], r#"["ubuntu-latest","windows-latest"]"#);
    let no_windows = Plan {
        event: "schedule",
        machines: r#"[{"name": "one", "os": "linux", "labels": ["one"]}]"#,
        ..Plan::default()
    }
    .run()
    .unwrap();
    assert_eq!(no_windows["hosted"], r#"["windows-latest"]"#);

    let by_hand = Plan {
        packages: "shell xtask",
        hosted: true,
        ..Plan::default()
    }
    .run()
    .unwrap();
    assert_eq!(by_hand["packages"], "shell xtask");
    assert_eq!(by_hand["hosted"], r#"["ubuntu-latest","windows-latest"]"#);
    assert_eq!(names(&by_hand), ["one", "two", "three"]);
    assert_eq!(Plan::default().run().unwrap()["packages"], "all");
}

#[test]
fn only_plain_names_reach_the_jobs() {
    if !python() {
        return;
    }
    // Anything but package names is refused: the names reach other commands.
    let odd = Plan {
        packages: "shell; echo $HOME",
        ..Plan::default()
    };
    assert!(odd.run().is_none());
    // The same for a machine: a name, a known system, labels, and only those
    // three fields go on.
    for machines in [
        r#"{"name": "one"}"#,
        r#"[{"name": "one", "os": "linux"}]"#,
        r#"[{"name": "one", "os": "amiga", "labels": ["one"]}]"#,
        r#"[{"name": "one two", "os": "linux", "labels": ["one"]}]"#,
        r#"[{"name": "one", "os": "linux", "labels": ["$(id)"]}]"#,
        "not json",
    ] {
        let bad = Plan {
            machines,
            ..Plan::default()
        };
        assert!(bad.run().is_none(), "{machines}");
    }
    let extra = Plan {
        machines: r#"[{"name": "one", "os": "linux", "labels": ["one"], "note": "x"}]"#,
        ..Plan::default()
    }
    .run()
    .unwrap();
    assert_eq!(
        extra["machines"],
        r#"[{"name": "one", "os": "linux", "labels": ["one"]}]"#
    );
}

/// The keys at one indent under a line, in order (a plain reading of the
/// workflow's layout; no YAML parser is needed for that).
pub(crate) fn keys(text: &str, under: Option<&str>, indent: usize) -> Vec<String> {
    let mut inside = under.is_none();
    let mut out = Vec::new();
    for line in text.lines() {
        let depth = line.len() - line.trim_start().len();
        let word = line.trim();
        if word.is_empty() || word.starts_with('#') {
            continue;
        }
        if let Some(parent) = under {
            if depth < indent {
                inside = line == parent;
                continue;
            }
        }
        if inside && depth == indent {
            if let Some((key, _)) = word.split_once(':') {
                out.push(key.to_string());
            }
        }
    }
    out
}

fn workflow() -> String {
    let path = Path::new(".github/workflows/desktop-qa.yml");
    std::fs::read_to_string(util::desktop_root().join(path)).unwrap()
}

#[test]
fn the_workflow_is_one_workflow() {
    let text = workflow();
    assert_eq!(
        keys(&text, None, 0),
        ["name", "on", "permissions", "concurrency", "env", "jobs"]
    );
    // Nightly and by hand only: a pull request starts nothing here, so no
    // change from outside reaches the machines.
    assert_eq!(
        keys(&text, Some("on:"), 2),
        ["schedule", "workflow_dispatch"]
    );
    assert!(!text.contains("pull_request"));
    assert_eq!(
        keys(&text, Some("jobs:"), 2),
        ["plan", "hosted", "machines", "report"]
    );
    // Every job says where it runs and how long it may take.
    for job in ["plan", "hosted", "machines", "report"] {
        let fields = keys(&text, Some(&format!("  {job}:")), 4);
        assert!(fields.contains(&"runs-on".to_string()), "{job}");
        assert!(fields.contains(&"timeout-minutes".to_string()), "{job}");
        assert!(fields.contains(&"steps".to_string()), "{job}");
    }
}

#[test]
fn the_workflow_plans_with_the_script_and_prefixed_names() {
    let text = workflow();
    assert!(text.contains("run: qa/ci/plan.sh >> \"$GITHUB_OUTPUT\""));
    commands_take_variables_with_prefixed_names(&text, &["CARGO_TERM_COLOR"]);
}

/// No step of a workflow pastes an expression into a command (inputs and
/// outputs reach commands as variables), and every variable the workflow
/// itself defines carries the prefix, apart from `known`: the ones other
/// tools read under their own names.
pub(crate) fn commands_take_variables_with_prefixed_names(text: &str, known: &[&str]) {
    let mut in_command = false;
    for line in text.lines() {
        let depth = line.len() - line.trim_start().len();
        let word = line.trim();
        if depth == 8 && word.starts_with("run:") {
            in_command = word.ends_with('|');
            assert!(!word.contains("${{"), "{word}");
        } else if in_command && (depth > 8 || word.is_empty()) {
            assert!(!word.contains("${{"), "{word}");
        } else {
            in_command = false;
        }
    }
    for block in text
        .split("\n")
        .collect::<Vec<_>>()
        .split(|line| line.trim() == "env:")
        .skip(1)
    {
        let indent = block[0].len() - block[0].trim_start().len();
        for line in block {
            if line.trim().starts_with('#') {
                continue;
            }
            if line.len() - line.trim_start().len() != indent {
                break;
            }
            let name = line.trim().split_once(':').unwrap().0;
            assert!(
                name.starts_with("ISONOMIC_") || known.contains(&name),
                "{name}"
            );
        }
    }
}
