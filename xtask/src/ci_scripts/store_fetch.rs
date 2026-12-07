// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! How `packaging/ci/common.sh` fetches the storage step: from a repository
//! of its own, with a key that is a file only for the length of the fetch.

use super::store::{World, STEP};

#[test]
fn the_storage_step_is_fetched_with_its_key_and_never_handed_one() {
    let world = World::new("fetch");
    // Where the step is kept: a repository of its own.
    world
        .scratch
        .write("remote/owner/steps.git/desktop-release/store.sh", STEP);
    let remote = world.scratch.path("remote/owner/steps.git");
    world.scratch.commit(&remote, "the step");
    // The host's keys are written down, never asked of the network.
    world
        .scratch
        .tool("ssh-keyscan", "echo used >> \"$SEEN\"; exit 1");
    let rewrite = format!(
        "url.file://{}/.insteadOf",
        world.scratch.path("remote").display()
    );
    let env = [
        ("ISONOMIC_STORE_STEPS", ""),
        ("ISONOMIC_STORE_REPO", "owner/steps"),
        ("ISONOMIC_STORE_KEY", "the-store-key"),
        ("GIT_CONFIG_COUNT", "1"),
        ("GIT_CONFIG_KEY_0", rewrite.as_str()),
        ("GIT_CONFIG_VALUE_0", "git@github.com:"),
    ];
    let ran = world.script("upload.sh", &["--check"], &env);
    assert!(ran.ok, "{}", ran.text);
    assert!(world.scratch.calls().contains("store check builds"));
    // The key was a file only while the step was fetched; the step never
    // saw it, and it is on no command line and not in the log.
    assert!(world.scratch.path("isonomic-store/steps/.git").is_dir());
    let hosts = world.scratch.read("isonomic-store/known_hosts");
    assert!(
        hosts.starts_with("github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAA"),
        "{hosts}"
    );
    assert!(!world.scratch.path("isonomic-store/key").exists());
    assert_eq!(world.scratch.read("seen"), "keys: \n");
    assert!(!world.scratch.calls().contains("the-store-key"));
    assert!(!ran.text.contains("the-store-key"), "{}", ran.text);

    // A second script of the same job uses the fetched step as it is.
    std::fs::remove_dir_all(&remote).unwrap();
    assert!(world.script("upload.sh", &["--check"], &env).ok);

    // A repository that cannot be read, a name that is not one, no key.
    let world = World::new("unfetched");
    for (change, why) in [
        (
            ("ISONOMIC_STORE_REPO", "owner/missing"),
            "could not be fetched",
        ),
        (
            ("ISONOMIC_STORE_REPO", "owner/steps --upload-pack=x"),
            "is not owner/name",
        ),
        (("ISONOMIC_STORE_REF", "--force"), "is not a branch"),
        (("ISONOMIC_STORE_KEY", ""), "no storage step is set up"),
    ] {
        let ran = world.script(
            "upload.sh",
            &["--check"],
            &[env[0], env[1], env[2], env[3], env[4], env[5], change],
        );
        assert!(!ran.ok && ran.text.contains(why), "{why}: {}", ran.text);
        assert!(!world.scratch.path("isonomic-store").exists(), "{why}");
    }
}
