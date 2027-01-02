// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A build in the private store for the publishing tests, and what
//! `publish.sh` refuses about it: an app that could never take an update
//! from this channel, and a Mac app that macOS would stop.

use super::run;
use super::store::{publish, World, BUILDS, COMMIT, RELEASE};
use crate::dist::{sha256_hex, Updates};

/// A build in the private store, as the Mac and a Linux machine upload it,
/// and a signing key. Returns the build's key.
pub fn a_build(world: &World) -> String {
    a_build_for(world, "stable")
}

/// The same, built to read `channel` and to trust the signing key.
pub fn a_build_for(world: &World, channel: &str) -> String {
    let mut openssl = world.scratch.command("openssl", &world.scratch.0);
    openssl.args(["genpkey", "-algorithm", "ed25519", "-out", "key.pem"]);
    assert!(run(openssl).ok);
    let mut openssl = world.scratch.command("bash", &world.scratch.0);
    openssl.args([
        "-c",
        "openssl pkey -in key.pem -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \\n'",
    ]);
    let updates = Updates {
        url: format!("https://updates.example/updates/{channel}.json"),
        key: run(openssl).text.trim().to_string(),
    };
    let build = format!("tags/0.9.0-225-{COMMIT}");
    let put = |file: &str, text: &str| {
        world
            .scratch
            .write(&format!("store/{BUILDS}/{build}/{file}"), text);
    };
    // The Linux manifest as package.sh writes it, the Mac's as the release
    // task does.
    let linux = "Isonomic-0.9.0-225-linux-x86_64";
    put(&format!("{linux}.tar.gz"), "the archive");
    let hash = sha256_hex(b"the archive");
    put(
        &format!("{linux}.tar.gz.sha256"),
        &format!("{hash}  {linux}.tar.gz\n"),
    );
    put(
        &format!("{linux}.json"),
        &format!(
            "{{\n  \"name\": \"Isonomic\",\n  \"version\": \"0.9.0\",\n  \"build\": \"225\",\n  \"file\": \"{linux}.tar.gz\",\n  \"size_bytes\": 11,\n  \"sha256\": \"{hash}\",\n  \"os\": \"linux\",\n  \"architectures\": [\"x86_64\"],\n  \"update_url\": \"{}\",\n  \"update_key\": \"{}\"\n}}\n",
            updates.url, updates.key
        ),
    );
    let mac = "Isonomic-0.9.0-225";
    put(&format!("{mac}.dmg"), "the image");
    let hash = sha256_hex(b"the image");
    put(
        &format!("{mac}.dmg.sha256"),
        &format!("{hash}  {mac}.dmg\n"),
    );
    let download = crate::dist::Download {
        file: &format!("{mac}.dmg"),
        size: 9,
        sha256: &hash,
        architectures: &["x86_64", "aarch64"],
        signed: "developer-id",
        notarized: true,
        updates: Some(&updates),
    };
    put(
        &format!("{mac}.json"),
        &crate::dist::manifest("Isonomic", "0.9.0", "225", &download),
    );
    put("Opening Isonomic the first time.md", "the note");
    build
}

#[test]
fn a_build_that_could_not_update_or_open_is_not_published() {
    let mac = "Isonomic-0.9.0-225";
    let linux = "Isonomic-0.9.0-225-linux-x86_64";
    let other_key = "0".repeat(64);
    for (name, manifest, field, value, why) in [
        (
            "no-key",
            mac,
            "update_key",
            "",
            "another update key or none",
        ),
        (
            "other-key",
            linux,
            "update_key",
            &*other_key,
            "another update key or none",
        ),
        (
            "no-address",
            mac,
            "update_url",
            "",
            "not built to read the stable channel",
        ),
        (
            "other-channel",
            linux,
            "update_url",
            "https://updates.example/updates/beta.json",
            "not built to read the stable channel",
        ),
        (
            "unsigned",
            mac,
            "signed",
            "ad-hoc",
            "not signed and notarized",
        ),
    ] {
        let world = World::new(name);
        let build = a_build(&world);
        change(&world, &build, manifest, field, value.into());
        let ran = publish(&world, &build, &[]);
        assert!(!ran.ok && ran.text.contains(why), "{name}: {}", ran.text);
        assert!(!world.stored(RELEASE).exists(), "{name}");
    }
    // Signed is not enough.
    let world = World::new("not-notarized");
    let build = a_build(&world);
    change(&world, &build, mac, "notarized", false.into());
    let ran = publish(&world, &build, &[]);
    assert!(
        !ran.ok && ran.text.contains("not signed and notarized"),
        "{}",
        ran.text
    );
}

/// Change one field of a manifest in the private store.
fn change(world: &World, build: &str, manifest: &str, field: &str, value: serde_json::Value) {
    let path = format!("store/{BUILDS}/{build}/{manifest}.json");
    let mut entry: serde_json::Value = serde_json::from_str(&world.scratch.read(&path)).unwrap();
    entry[field] = value;
    let text = serde_json::to_string_pretty(&entry).unwrap() + "\n";
    world.scratch.write(&path, &text);
}
