// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The shape of the release and publish workflows: when each starts, that
//! the plan decides what runs, that a build is checked to have somewhere to
//! go before it is made, that nothing is left on a run's page, and that
//! publishing waits in the environment the release owner approves.

use crate::qa_plan::{commands_take_variables_with_prefixed_names, keys};
use crate::util;

/// A workflow's text without its comment lines.
fn workflow(name: &str) -> String {
    let path = util::desktop_root().join(".github/workflows").join(name);
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect();
    lines.join("\n")
}

/// One job's lines.
fn job(text: &str, name: &str) -> String {
    let mut lines = text
        .lines()
        .skip_while(|line| *line != format!("  {name}:"))
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with("    "))
        .collect::<Vec<_>>();
    assert!(!lines.is_empty(), "no job {name}");
    lines.push("");
    lines.join("\n")
}

/// Variables other tools read under their own names.
const KNOWN: [&str; 7] = [
    "CARGO_TERM_COLOR",
    "CARGO_NET_GIT_FETCH_WITH_CLI",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_KEY_0",
    "GIT_CONFIG_VALUE_0",
    "GIT_CONFIG_KEY_1",
    "GIT_CONFIG_VALUE_1",
];

fn every_action_is_pinned(text: &str) {
    // An action kept in this repository is the commit being checked.
    let outside = |line: &&str| line.contains("uses:") && !line.contains("uses: ./");
    for line in text.lines().filter(outside) {
        let at = line.split('@').nth(1).unwrap_or_default();
        let commit = at.split_whitespace().next().unwrap_or_default();
        assert!(
            commit.len() == 40 && commit.chars().all(|c| c.is_ascii_hexdigit()),
            "{line}"
        );
    }
}

#[test]
fn the_release_workflow_builds_what_the_plan_says() {
    let text = workflow("release.yml");
    assert_eq!(
        keys(&text, None, 0),
        ["name", "on", "permissions", "concurrency", "env", "jobs"]
    );
    // Nightly, by hand and on a tag: a pull request starts nothing here.
    assert_eq!(
        keys(&text, Some("on:"), 2),
        ["schedule", "workflow_dispatch", "push"]
    );
    assert!(text.contains("  push:\n    tags: [\"v*\"]\n"));
    assert!(!text.contains("pull_request"));
    assert_eq!(keys(&text, Some("jobs:"), 2), ["plan", "macos", "package"]);
    for name in ["plan", "macos", "package"] {
        let fields = keys(&text, Some(&format!("  {name}:")), 4);
        for field in ["runs-on", "timeout-minutes", "steps"] {
            assert!(fields.contains(&field.to_string()), "{name}: {field}");
        }
    }

    let plan = job(&text, "plan");
    assert!(plan.contains("run: packaging/ci/plan.sh >> \"$GITHUB_OUTPUT\""));
    for (variable, value) in [
        ("ISONOMIC_RELEASE_EVENT", "github.event_name"),
        ("ISONOMIC_RELEASE_REF_TYPE", "github.ref_type"),
        ("ISONOMIC_RELEASE_REF_NAME", "github.ref_name"),
        ("ISONOMIC_NIGHTLY", "vars.ISONOMIC_NIGHTLY"),
        ("ISONOMIC_RELEASE_LINUX", "inputs.linux"),
        ("ISONOMIC_RELEASE_WINDOWS", "inputs.windows"),
        ("ISONOMIC_MAC_MACHINE", "vars.ISONOMIC_MAC_MACHINE"),
    ] {
        assert!(
            plan.contains(&format!("{variable}: ${{{{ {value} }}}}")),
            "{variable}"
        );
    }
    for output in ["run", "kind", "mac", "machines"] {
        assert!(
            plan.contains(&format!(
                "      {output}: ${{{{ steps.plan.outputs.{output} }}}}"
            )),
            "{output}"
        );
    }
    // The plan holds no secret and cannot ask for the run's identity.
    assert!(!plan.contains("secrets.") && !plan.contains("id-token"));

    // Both building jobs wait for the plan, run where it says, and take
    // the build's kind from it.
    let (macos, package) = (job(&text, "macos"), job(&text, "package"));
    let (macos, package) = (macos.as_str(), package.as_str());
    assert!(macos.contains("runs-on: ${{ fromJSON(needs.plan.outputs.mac) }}"));
    assert!(package.contains("machine: ${{ fromJSON(needs.plan.outputs.machines) }}"));
    assert!(package.contains("runs-on: ${{ matrix.machine.labels }}"));
    for (name, part, build) in [
        ("macos", macos, "run: cargo xtask release"),
        ("package", package, "run: packaging/ci/package.sh"),
    ] {
        assert!(part.contains("    needs: plan\n"), "{name}");
        assert!(
            part.contains("    if: needs.plan.outputs.run == 'true'"),
            "{name}"
        );
        assert!(
            part.contains("ISONOMIC_BUILD_KIND: ${{ needs.plan.outputs.kind }}"),
            "{name}"
        );
        // Checked out with its history, prepared, shown to have somewhere
        // to go, built, then stored: in that order, and stored last.
        let order = [
            "fetch-depth: 0",
            "run: packaging/ci/prepare.sh",
            "run: packaging/ci/upload.sh --check",
            build,
            "run: packaging/ci/upload.sh\n",
        ];
        let mut from = 0;
        for step in order {
            let at = part[from..].find(step);
            assert!(at.is_some(), "{name}: {step} is missing or out of order");
            from += at.unwrap() + step.len();
        }
        assert!(part.trim_end().ends_with("run: packaging/ci/upload.sh"));
        // The key that reads the storage step reaches those two steps only.
        assert_eq!(part.matches("secrets.ISONOMIC_STORE_KEY").count(), 2);
    }
    // With no other download asked for, there is no machine to wait for.
    assert!(package.contains("&& needs.plan.outputs.machines != '[]'\n"));
    // The Mac's keychain is removed whatever happened to the build.
    let remove = macos
        .find("run: packaging/ci/mac-keychain.sh remove")
        .unwrap();
    assert!(macos[..remove].contains("if: always() && steps.sign.outcome != 'skipped'"));
    assert!(macos.find("run: packaging/ci/mac-keychain.sh add").unwrap() < remove);

    // Nothing is left on the run's page, and nothing goes to a release page.
    assert!(!text.contains("upload-artifact") && !text.contains("contents: write"));
    // Cargo reaches the harness without a key, however its address is
    // spelled in a manifest; an HTTPS address needs no rewrite.
    for address in [
        "ssh://git@github.com/isonomic-org/",
        "ssh://git@github.com:22/isonomic-org/",
    ] {
        assert!(text.contains(&format!(": {address}\n")), "{address}");
    }
    let manifest = std::fs::read_to_string(util::desktop_root().join("Cargo.toml")).unwrap();
    for line in manifest.lines().filter(|line| line.contains("git = \"")) {
        assert!(
            line.contains("\"ssh://git@github.com/isonomic-org/")
                || line.contains("\"ssh://git@github.com:22/isonomic-org/")
                || line.contains("\"https://github.com/isonomic-org/"),
            "{line}"
        );
    }
    every_action_is_pinned(&text);
    commands_take_variables_with_prefixed_names(&text, &KNOWN);
}

#[test]
fn publishing_starts_by_hand_and_waits_in_the_release_environment() {
    let text = workflow("publish.yml");
    assert_eq!(
        keys(&text, None, 0),
        ["name", "on", "permissions", "concurrency", "jobs"]
    );
    assert_eq!(keys(&text, Some("on:"), 2), ["workflow_dispatch"]);
    assert_eq!(keys(&text, Some("jobs:"), 2), ["publish"]);
    let publish = job(&text, "publish");
    // The environment the job waits in is the one the script asks about.
    assert!(publish.contains("    environment: release\n"));
    assert!(publish.contains("ISONOMIC_ENVIRONMENT: release\n"));
    assert!(publish.contains("ISONOMIC_RUN_TOKEN: ${{ github.token }}"));
    assert!(publish.contains(
        "run: packaging/ci/publish.sh \"$ISONOMIC_PUBLISH_BUILD\" \"$ISONOMIC_PUBLISH_CHANNEL\""
    ));
    // The signing key is a secret, never a variable.
    assert!(
        publish.contains("ISONOMIC_UPDATE_SIGNING_KEY: ${{ secrets.ISONOMIC_UPDATE_SIGNING_KEY }}")
    );
    assert!(!text.contains("vars.ISONOMIC_UPDATE_SIGNING_KEY"));
    // Two publishes to one channel never run at once.
    assert!(text.contains("  group: publish-${{ inputs.channel }}\n  cancel-in-progress: false"));
    assert!(!text.contains("contents: write"));
    // It may ask whether the environment has a reviewer.
    assert!(text.contains("  actions: read\n"));
    every_action_is_pinned(&text);
    commands_take_variables_with_prefixed_names(&text, &KNOWN);
}

#[test]
fn the_app_stories_run_the_check_build_and_hold_no_secret() {
    let text = workflow("app-stories.yml");
    assert_eq!(
        keys(&text, Some("on:"), 2),
        ["schedule", "workflow_dispatch"]
    );
    let app = job(&text, "app");
    assert!(app.contains("qa/app/build.sh"));
    assert!(app.contains("runs-on: ${{ matrix.os }}"));
    // GitHub's own machines are for the check build only: nothing is
    // signed, released or stored from here.
    for never in ["secrets.", "id-token", "contents: write", "xtask release"] {
        assert!(!text.contains(never), "{never}");
    }
    commands_take_variables_with_prefixed_names(&text, &KNOWN);
}

#[test]
fn every_workflow_pins_its_actions_and_keeps_no_credentials() {
    let names = [
        "app-stories.yml",
        "ci.yml",
        "desktop-qa.yml",
        "publish.yml",
        "release.yml",
    ];
    for name in names {
        let text = workflow(name);
        every_action_is_pinned(&text);
        let lines: Vec<&str> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            if !line.contains("uses: actions/checkout@") {
                continue;
            }
            // The step's own lines, up to the next step.
            let step = lines[at + 1..]
                .iter()
                .take_while(|next| !next.trim_start().starts_with("- "));
            let kept = step
                .into_iter()
                .any(|next| next.trim() == "persist-credentials: false");
            assert!(kept, "{name}: {line}");
        }
    }
    // The Rust checks are the shared ones, called directly from the job
    // `rust`, so their check names stay `rust / ...`.
    let ci = job(&workflow("ci.yml"), "rust");
    assert!(
        ci.starts_with("    uses: isonomic-org/isonomic-sdk/.github/workflows/rust-ci-shared.yml@"),
        "{ci}"
    );
    assert!(!ci.contains("secrets: inherit"), "{ci}");
}
