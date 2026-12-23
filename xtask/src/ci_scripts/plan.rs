// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `packaging/ci/plan.sh`: when a release run builds, what kind of build it
//! is, and on which machines.

use std::collections::BTreeMap;

use super::{run, script, Scratch};

/// The plan's outputs for one start of the workflow.
fn plan(env: &[(&str, &str)]) -> Option<BTreeMap<String, String>> {
    let scratch = Scratch::new("plan");
    let mut command = scratch.command("bash", &scratch.0);
    command.arg(script("plan.sh")).envs(env.iter().copied());
    command.stderr(std::process::Stdio::null());
    let ran = run(command);
    ran.ok.then(|| {
        ran.text
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    })
}

/// The names of the planned machines, and each one's labels and argument.
fn machines(plan: &BTreeMap<String, String>) -> Vec<(String, Vec<String>, String)> {
    let value: serde_json::Value = serde_json::from_str(&plan["machines"]).unwrap();
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|machine| {
            let labels = machine["labels"].as_array().unwrap();
            (
                machine["name"].as_str().unwrap().to_string(),
                labels
                    .iter()
                    .map(|label| label.as_str().unwrap().to_string())
                    .collect(),
                machine["prepare"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

const EVENT: &str = "ISONOMIC_RELEASE_EVENT";
const MAIN: (&str, &str) = ("ISONOMIC_RELEASE_REF_NAME", "main");

#[test]
fn a_nightly_builds_only_once_it_is_switched_on() {
    let off = plan(&[(EVENT, "schedule"), MAIN]).unwrap();
    assert_eq!(off["run"], "false");
    let other = plan(&[(EVENT, "schedule"), MAIN, ("ISONOMIC_NIGHTLY", "yes")]).unwrap();
    assert_eq!(other["run"], "false");
    let on = plan(&[(EVENT, "schedule"), MAIN, ("ISONOMIC_NIGHTLY", "true")]).unwrap();
    assert_eq!(on["run"], "true");
    assert_eq!(on["kind"], "nightly");
    // By hand and on a tag it builds, switch or no switch.
    assert_eq!(
        plan(&[(EVENT, "workflow_dispatch")]).unwrap()["run"],
        "true"
    );
    assert_eq!(plan(&[(EVENT, "push")]).unwrap()["run"], "true");
    // Any other start is refused.
    assert!(plan(&[(EVENT, "pull_request")]).is_none());
    assert!(plan(&[]).is_none());
}

#[test]
fn the_kind_follows_the_branch_or_tag() {
    let kind = |env: &[(&str, &str)]| {
        let mut all = vec![(EVENT, "workflow_dispatch")];
        all.extend_from_slice(env);
        plan(&all).unwrap()["kind"].clone()
    };
    assert_eq!(kind(&[MAIN]), "nightly");
    assert_eq!(
        kind(&[("ISONOMIC_RELEASE_REF_NAME", "a-branch")]),
        "branches"
    );
    assert_eq!(kind(&[]), "branches");
    let tag = ("ISONOMIC_RELEASE_REF_TYPE", "tag");
    assert_eq!(
        kind(&[tag, ("ISONOMIC_RELEASE_REF_NAME", "v0.9.0")]),
        "tags"
    );
    // A tag called main is still a tag.
    assert_eq!(kind(&[tag, MAIN]), "tags");
}

#[test]
fn a_run_by_hand_builds_the_mac_and_what_it_asks_for() {
    let names = |env: &[(&str, &str)]| -> Vec<String> {
        machines(&plan(env).unwrap())
            .into_iter()
            .map(|machine| machine.0)
            .collect()
    };
    let windows = ("ISONOMIC_RELEASE_WINDOWS", "true");
    let linux = ("ISONOMIC_RELEASE_LINUX", "true");
    let by_hand = (EVENT, "workflow_dispatch");
    assert!(names(&[by_hand]).is_empty());
    assert_eq!(plan(&[by_hand]).unwrap()["machines"], "[]");
    assert_eq!(names(&[by_hand, windows]), ["windows-x64"]);
    assert_eq!(names(&[by_hand, linux]), ["linux-x64", "linux-arm64"]);
    assert_eq!(
        names(&[by_hand, linux, windows]),
        ["linux-x64", "linux-arm64", "windows-x64"]
    );
    let not_windows = ("ISONOMIC_RELEASE_WINDOWS", "false");
    let not_linux = ("ISONOMIC_RELEASE_LINUX", "false");
    assert!(names(&[by_hand, not_linux, not_windows]).is_empty());
    // Never on a nightly or a tag, whatever is set.
    for event in ["schedule", "push"] {
        assert_eq!(
            names(&[(EVENT, event), windows, ("ISONOMIC_NIGHTLY", "true")]),
            ["linux-x64", "linux-arm64"]
        );
    }
}

#[test]
fn every_machine_is_a_registered_one_and_only_windows_goes_without_the_engine() {
    let plan = plan(&[
        (EVENT, "workflow_dispatch"),
        ("ISONOMIC_RELEASE_LINUX", "true"),
        ("ISONOMIC_RELEASE_WINDOWS", "true"),
    ])
    .unwrap();
    let mac: Vec<String> = serde_json::from_str(&plan["mac"]).unwrap();
    let mut all = vec![("macos".to_string(), mac, String::new())];
    all.extend(machines(&plan));
    for (name, _, prepare) in &all[1..] {
        let engine = if name.starts_with("windows") {
            ""
        } else {
            "--engine"
        };
        assert_eq!(prepare, engine, "{name}");
    }
    for (name, labels, _) in &all {
        // One of GitHub's machines only when the settings say so: these
        // jobs hold signing secrets.
        assert_eq!(labels[0], "self-hosted", "{name}");
        assert_eq!(labels.last().unwrap(), "isonomic-desktop-qa", "{name}");
        assert!(
            !labels.iter().any(|label| label.contains("latest")),
            "{name}"
        );
    }
}

#[test]
fn the_mac_is_built_on_a_hosted_machine_only_when_that_is_set() {
    let mac = |machine: &str| {
        plan(&[
            (EVENT, "workflow_dispatch"),
            ("ISONOMIC_MAC_MACHINE", machine),
        ])
        .map(|plan| plan["mac"].clone())
    };
    // An unset variable reaches the script empty.
    assert_eq!(mac(""), mac("registered"));
    assert!(mac("").unwrap().contains("self-hosted"));
    assert_eq!(mac("hosted").unwrap(), "[\"macos-15\"]");
    assert!(mac("anything else").is_none());
}
