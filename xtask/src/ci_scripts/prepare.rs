// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `packaging/ci/prepare.sh`: which sibling folders it makes, keeps, moves
//! and refuses, and that it deletes none.

use std::path::PathBuf;

use super::{desktop, run, script, Ran, Scratch};

/// Stand-ins for the repositories, and this repository beside where their
/// checkouts go.
struct World {
    scratch: Scratch,
    /// This repository's stand-in: `work/isonomic-desktop`.
    desktop: PathBuf,
    /// The SDK's two commits: the pin, and a later one.
    sdk: [String; 2],
}

/// The folders the checkouts go in. The account repository's is
/// `isonomic-id`, the path the engine's manifest names.
const SIBLINGS: [&str; 6] = [
    "isonomic-sdk",
    "isonomic-ui",
    "isonomic-chat",
    "isonomic-capsule",
    "isonomic-id",
    "isonomic-inference",
];

impl World {
    fn new(name: &str) -> Self {
        let scratch = Scratch::new(name);
        let origin = |repo: &str| scratch.path(&format!("origin/{repo}.git"));
        let commit = |repo: &str, file: &str, text: &str| {
            scratch.write(&format!("origin/{repo}.git/{file}"), text);
            scratch.commit(&origin(repo), file)
        };
        let ui = commit("isonomic-ui", "ui.txt", "ui");
        let chat = commit("isonomic-chat", "chat.txt", "chat");
        let id = commit("isonomic-account", "id.txt", "id");
        let inference = commit("isonomic-inference", "inference.txt", "inference");
        // The SDK names the UI's commit, as the real one does.
        scratch.write("origin/isonomic-sdk.git/UI_REF", &ui);
        let first = commit("isonomic-sdk", "sdk.txt", "one");
        let second = commit("isonomic-sdk", "sdk.txt", "two");
        scratch.write("origin/isonomic-capsule.git/SDK_REF", &first);
        scratch.write("origin/isonomic-capsule.git/ID_REF", &id);
        scratch.write("origin/isonomic-capsule.git/INFERENCE_REF", &inference);
        scratch.write("origin/isonomic-capsule.git/.gitignore", "/sidecars/\n");
        let capsule = commit("isonomic-capsule", "engine.txt", "engine");

        let desktop = desktop(&scratch, "work/isonomic-desktop");
        scratch.write("work/isonomic-desktop/SDK_REF", &format!("{first}\n"));
        scratch.write("work/isonomic-desktop/CHAT_REF", &format!("{chat}\n"));
        scratch.write("work/isonomic-desktop/CAPSULE_REF", &format!("{capsule}\n"));
        scratch.commit(&desktop, "the window");
        Self {
            scratch,
            desktop,
            sdk: [first, second],
        }
    }

    /// Run the script, with the repositories' address pointed at the
    /// stand-ins. `env` is added to its environment.
    fn prepare(&self, args: &[&str], env: &[(&str, &str)]) -> Ran {
        let mut command = self.scratch.command("bash", &self.desktop);
        command
            .arg(script("prepare.sh"))
            .args(args)
            .env("GIT_CONFIG_COUNT", "2")
            .env(
                "GIT_CONFIG_KEY_0",
                format!(
                    "url.file://{}/.insteadOf",
                    self.scratch.path("origin").display()
                ),
            )
            .env("GIT_CONFIG_VALUE_0", "https://github.com/isonomic-org/")
            .env("GIT_CONFIG_KEY_1", "uploadpack.allowAnySHA1InWant")
            .env("GIT_CONFIG_VALUE_1", "true")
            .envs(env.iter().copied());
        run(command)
    }

    /// As a workflow run does, in the run's own work folder.
    fn prepare_in_a_run(&self, args: &[&str]) -> Ran {
        let work = self.scratch.path("work");
        self.prepare(
            args,
            &[
                ("GITHUB_ACTIONS", "true"),
                ("GITHUB_WORKSPACE", work.to_str().unwrap()),
            ],
        )
    }

    fn sibling(&self, repo: &str) -> PathBuf {
        self.scratch.path(&format!("work/{repo}"))
    }

    fn head(&self, repo: &str) -> String {
        self.scratch
            .git(&self.sibling(repo), &["rev-parse", "HEAD"])
    }

    /// Pin the SDK's later commit.
    fn move_the_pin(&self) {
        self.scratch.write(
            "work/isonomic-desktop/SDK_REF",
            &format!("{}\n", self.sdk[1]),
        );
    }

    /// The script refused `repo`'s folder, and left it at `head`.
    fn refused(&self, ran: &Ran, repo: &str, head: &str) {
        assert!(!ran.ok, "{}", ran.text);
        assert!(ran.text.contains("Nothing was removed"), "{}", ran.text);
        assert_eq!(self.head(repo), head);
    }
}

#[test]
fn a_first_run_checks_out_every_pin() {
    let world = World::new("first");
    let env = world.scratch.path("env");
    let ran = world.prepare(&["--engine"], &[("GITHUB_ENV", env.to_str().unwrap())]);
    assert!(ran.ok, "{}", ran.text);
    assert!(ran.text.contains("version 0.9.0, build 1,"), "{}", ran.text);
    assert_eq!(world.scratch.read("env"), "ISONOMIC_BUILD_NUMBER=1\n");
    for repo in SIBLINGS {
        // The script wrote down the commit it checked out.
        let mark = world
            .scratch
            .read(&format!("work/{repo}/.git/isonomic-release-checkout"));
        assert_eq!(mark.trim(), world.head(repo), "{repo}");
    }
    assert_eq!(world.head("isonomic-sdk"), world.sdk[0]);
    // The UI's pin came from the SDK checkout.
    assert!(world.sibling("isonomic-ui").join("ui.txt").is_file());
    // The account repository went in the folder the engine names.
    assert!(world.sibling("isonomic-id").join("id.txt").is_file());
    assert!(!world.sibling("isonomic-account").exists());
}

#[test]
fn a_ui_pin_of_its_own_wins_over_the_sdks() {
    let world = World::new("own-ui");
    world
        .scratch
        .write("origin/isonomic-ui.git/ui.txt", "later");
    let origin = world.scratch.path("origin/isonomic-ui.git");
    let later = world.scratch.commit(&origin, "later");
    world
        .scratch
        .write("work/isonomic-desktop/UI_REF", &format!("{later}\n"));
    let ran = world.prepare(&[], &[]);
    assert!(ran.ok, "{}", ran.text);
    assert_eq!(world.head("isonomic-ui"), later);
    assert_eq!(world.scratch.read("work/isonomic-ui/ui.txt"), "later");
}

#[test]
fn without_the_engine_flag_the_engine_is_left_out() {
    let world = World::new("window-only");
    assert!(world.prepare(&[], &[]).ok);
    assert!(world.sibling("isonomic-chat").is_dir());
    assert!(!world.sibling("isonomic-capsule").exists());
}

#[test]
fn a_folder_at_the_pin_is_kept_with_what_is_in_it() {
    let world = World::new("kept");
    // Somebody's own clone, at the pinned commit, with work in it.
    let sdk = world.sibling("isonomic-sdk");
    let origin = world.scratch.path("origin/isonomic-sdk.git");
    world.scratch.git(
        &world.scratch.0,
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            sdk.to_str().unwrap(),
        ],
    );
    world.scratch.git(&sdk, &["checkout", "-q", &world.sdk[0]]);
    world
        .scratch
        .write("work/isonomic-sdk/sdk.txt", "my change");
    let ran = world.prepare(&[], &[]);
    assert!(ran.ok, "{}", ran.text);
    assert!(ran.text.contains("isonomic-sdk kept"), "{}", ran.text);
    assert_eq!(world.scratch.read("work/isonomic-sdk/sdk.txt"), "my change");
}

#[test]
fn its_own_untouched_checkout_moves_to_a_new_pin() {
    let world = World::new("moved");
    assert!(world.prepare(&[], &[]).ok);
    world.move_the_pin();
    let ran = world.prepare(&[], &[]);
    assert!(ran.ok, "{}", ran.text);
    assert!(ran.text.contains("isonomic-sdk moved"), "{}", ran.text);
    assert_eq!(world.head("isonomic-sdk"), world.sdk[1]);
    assert_eq!(world.scratch.read("work/isonomic-sdk/sdk.txt"), "two");
    let mark = world
        .scratch
        .read("work/isonomic-sdk/.git/isonomic-release-checkout");
    assert_eq!(mark.trim(), world.sdk[1]);
}

#[test]
fn a_commit_made_in_its_checkout_is_never_lost() {
    let world = World::new("committed");
    assert!(world.prepare(&[], &[]).ok);
    // Work committed on the detached HEAD: no branch, no change, no new
    // file, and still somebody's work.
    world.scratch.write("work/isonomic-sdk/sdk.txt", "my work");
    let mine = world.scratch.commit(&world.sibling("isonomic-sdk"), "mine");
    world.move_the_pin();
    let ran = world.prepare(&[], &[]);
    world.refused(&ran, "isonomic-sdk", &mine);
    assert_eq!(world.scratch.read("work/isonomic-sdk/sdk.txt"), "my work");
}

#[test]
fn a_checkout_somebody_worked_in_is_refused() {
    type Work = fn(&World);
    let kinds: [(&str, Work); 4] = [
        ("changed", |w| {
            w.scratch.write("work/isonomic-sdk/sdk.txt", "edited");
        }),
        ("new-file", |w| {
            w.scratch.write("work/isonomic-sdk/notes.txt", "notes");
        }),
        ("branch", |w| {
            let sdk = w.sibling("isonomic-sdk");
            w.scratch.git(&sdk, &["branch", "mine"]);
        }),
        ("tag", |w| {
            let sdk = w.sibling("isonomic-sdk");
            w.scratch.git(&sdk, &["tag", "mine"]);
        }),
    ];
    for (name, work) in kinds {
        let world = World::new(name);
        assert!(world.prepare(&[], &[]).ok);
        work(&world);
        world.move_the_pin();
        let ran = world.prepare(&[], &[]);
        world.refused(&ran, "isonomic-sdk", &world.sdk[0]);
        if name == "new-file" {
            assert!(world.sibling("isonomic-sdk").join("notes.txt").is_file());
        }
    }
}

#[test]
fn a_folder_it_did_not_make_is_refused() {
    // Somebody's clone, not at the pin.
    let world = World::new("theirs");
    let sdk = world.sibling("isonomic-sdk");
    let origin = world.scratch.path("origin/isonomic-sdk.git");
    world.scratch.git(
        &world.scratch.0,
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            sdk.to_str().unwrap(),
        ],
    );
    let ran = world.prepare(&[], &[]);
    world.refused(&ran, "isonomic-sdk", &world.sdk[1]);

    // A folder that is no checkout at all.
    let world = World::new("plain");
    world.scratch.write("work/isonomic-sdk/notes.txt", "notes");
    let ran = world.prepare(&[], &[]);
    assert!(
        !ran.ok && ran.text.contains("Nothing was removed"),
        "{}",
        ran.text
    );
    assert_eq!(world.scratch.read("work/isonomic-sdk/notes.txt"), "notes");

    // A link to a checkout elsewhere, in a run's folder too.
    let world = World::new("link");
    world.scratch.write("elsewhere/notes.txt", "notes");
    std::os::unix::fs::symlink(world.scratch.path("elsewhere"), sdk_of(&world)).unwrap();
    for ran in [world.prepare(&[], &[]), world.prepare_in_a_run(&[])] {
        assert!(!ran.ok && ran.text.contains("is a link"), "{}", ran.text);
        assert_eq!(world.scratch.read("elsewhere/notes.txt"), "notes");
    }
}

fn sdk_of(world: &World) -> PathBuf {
    world.sibling("isonomic-sdk")
}

#[test]
fn a_run_moves_its_checkouts_and_keeps_what_the_engine_built() {
    let world = World::new("run");
    assert!(world.prepare_in_a_run(&["--engine"]).ok);
    // What a build leaves: the engine's services (ignored), a changed
    // file and a stray one.
    world
        .scratch
        .write("work/isonomic-capsule/sidecars/database/bin", "built");
    world.scratch.write("work/isonomic-capsule/engine.txt", "x");
    world.scratch.write("work/isonomic-capsule/stray.txt", "x");
    world.scratch.write("work/isonomic-sdk/sdk.txt", "x");
    let ran = world.prepare_in_a_run(&["--engine"]);
    assert!(ran.ok, "{}", ran.text);
    assert_eq!(
        world
            .scratch
            .read("work/isonomic-capsule/sidecars/database/bin"),
        "built"
    );
    assert_eq!(
        world.scratch.read("work/isonomic-capsule/engine.txt"),
        "engine"
    );
    assert!(!world.sibling("isonomic-capsule").join("stray.txt").exists());
    assert_eq!(world.scratch.read("work/isonomic-sdk/sdk.txt"), "one");

    // A new pin: moved in place, with the services still there.
    world.move_the_pin();
    let ran = world.prepare_in_a_run(&[]);
    assert!(ran.ok, "{}", ran.text);
    assert_eq!(world.head("isonomic-sdk"), world.sdk[1]);
    assert_eq!(world.scratch.read("work/isonomic-sdk/sdk.txt"), "two");
    assert_eq!(
        world
            .scratch
            .read("work/isonomic-capsule/sidecars/database/bin"),
        "built"
    );
}

#[test]
fn a_run_names_a_commit_it_did_not_check_out_before_it_moves_on() {
    let world = World::new("kept");
    assert!(world.prepare_in_a_run(&[]).ok);
    // Somebody commits in the run's checkout.
    world.scratch.write("work/isonomic-sdk/work.txt", "work");
    let made = world.scratch.commit(&sdk_of(&world), "work");
    world.move_the_pin();
    let ran = world.prepare_in_a_run(&[]);
    assert!(ran.ok, "{}", ran.text);
    assert_eq!(world.head("isonomic-sdk"), world.sdk[1]);
    let kept = format!("refs/isonomic/kept/{made}");
    assert!(ran.text.contains(&kept), "{}", ran.text);
    assert_eq!(
        world.scratch.git(&sdk_of(&world), &["rev-parse", &kept]),
        made
    );
    assert_eq!(
        world
            .scratch
            .git(&sdk_of(&world), &["show", &format!("{kept}:work.txt")]),
        "work"
    );

    // The commit the script itself checked out needs no name.
    world.scratch.write(
        "work/isonomic-desktop/SDK_REF",
        &format!("{}\n", world.sdk[0]),
    );
    let ran = world.prepare_in_a_run(&[]);
    assert!(ran.ok && !ran.text.contains("kept"), "{}", ran.text);
    let refs = world.scratch.git(&sdk_of(&world), &["for-each-ref"]);
    assert_eq!(refs.lines().count(), 1, "{refs}");
}

#[test]
fn a_fetch_that_failed_can_be_tried_again() {
    let world = World::new("again");
    world
        .scratch
        .write("work/isonomic-desktop/CHAT_REF", &"0".repeat(40));
    assert!(!world.prepare(&[], &[]).ok);
    let chat = world.scratch.git(
        &world.scratch.path("origin/isonomic-chat.git"),
        &["rev-parse", "HEAD"],
    );
    world.scratch.write("work/isonomic-desktop/CHAT_REF", &chat);
    let ran = world.prepare(&[], &[]);
    assert!(ran.ok, "{}", ran.text);
    assert_eq!(world.head("isonomic-chat"), chat);
}

#[test]
fn an_engine_on_another_sdk_is_refused() {
    let world = World::new("sdk-differs");
    world.move_the_pin();
    let ran = world.prepare(&["--engine"], &[]);
    assert!(!ran.ok && ran.text.contains("move one pin"), "{}", ran.text);
}

#[test]
fn a_tag_must_be_the_workspace_version() {
    let world = World::new("tag");
    let tag = |name| [("GITHUB_REF_TYPE", "tag"), ("GITHUB_REF_NAME", name)];
    let ran = world.prepare(&[], &tag("v0.9.1"));
    assert!(!ran.ok && ran.text.contains("tag v0.9.0"), "{}", ran.text);
    assert!(!world.sibling("isonomic-sdk").exists());
    assert!(world.prepare(&[], &tag("v0.9.0")).ok);
}

#[test]
fn a_shallow_checkout_is_refused() {
    let world = World::new("shallow");
    world.scratch.commit(&world.desktop, "a second commit");
    let shallow = world.scratch.path("work/shallow");
    let from = format!("file://{}", world.desktop.display());
    world.scratch.git(
        &world.scratch.0,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            &from,
            shallow.to_str().unwrap(),
        ],
    );
    let mut command = world.scratch.command("bash", &shallow);
    command.arg(script("prepare.sh"));
    let ran = run(command);
    assert!(!ran.ok && ran.text.contains("shallow"), "{}", ran.text);
    assert!(!world.sibling("isonomic-sdk").exists());
}
