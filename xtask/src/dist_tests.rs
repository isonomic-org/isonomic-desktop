// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tests for `dist`: the release folder's names, hash and manifest, and
//! the order of a release's steps.

use super::*;
use crate::edition::{APP, TEST};

#[test]
fn the_name_carries_the_version_and_build() {
    assert_eq!(file_stem("Isonomic", "0.0.1", "214"), "Isonomic-0.0.1-214");
    let test = file_stem(TEST.name, "0.0.1", "214");
    assert_eq!(test, "Isonomic-Test-0.0.1-214");
}

#[test]
fn the_hash_is_sha256_in_hex() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn the_manifest_says_what_the_download_is() {
    let mut download = Download {
        file: "Isonomic-0.0.1-214.dmg",
        size: 1234,
        sha256: "ab",
        architectures: &["x86_64", "aarch64"],
        signed: "ad-hoc",
        notarized: false,
        updates: None,
    };
    let text = manifest("Isonomic", "0.0.1", "214", &download);
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["version"], "0.0.1");
    assert_eq!(value["build"], "214");
    assert_eq!(value["size_bytes"], 1234);
    assert_eq!(value["minimum_macos"], MINIMUM_MACOS);
    assert_eq!(value["architectures"][1], "aarch64");
    assert_eq!(value["signed"], "ad-hoc");
    assert_eq!(value["notarized"], false);
    assert_eq!(value["update_url"], "");
    assert_eq!(value["update_key"], "");

    let updates = Updates {
        url: "https://updates.example/updates/stable.json".into(),
        key: "ab".repeat(32),
    };
    download.updates = Some(&updates);
    download.signed = "developer-id";
    download.notarized = true;
    let text = manifest("Isonomic", "0.0.1", "214", &download);
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["signed"], "developer-id");
    assert_eq!(value["notarized"], true);
    assert_eq!(value["update_url"], updates.url.as_str());
    assert_eq!(value["update_key"], updates.key.as_str());
}

#[test]
fn update_settings_the_app_would_not_take_stop_the_release() {
    let read = |url: &str, key: &str| Updates::read(Some(url.into()), Some(key.into()));
    let url = "https://updates.example/updates/stable.json";
    let key = "ab".repeat(32);
    assert_eq!(Updates::read(None, None), Ok(None));
    // An unset variable reaches the build empty.
    assert_eq!(read("", ""), Ok(None));
    let set = read(url, &key).unwrap().unwrap();
    assert_eq!((set.url.as_str(), set.key.as_str()), (url, key.as_str()));
    // Written down as publishing compares it.
    let spelled = format!("{}\n", key.to_uppercase());
    assert_eq!(read(url, &spelled).unwrap().unwrap().key, key);
    for (url, key) in [
        (url, ""),
        ("", &*key),
        (url, "abcd"),
        ("https://updates.example/", &key),
        ("http://updates.example/updates/stable.json", &key),
    ] {
        assert!(read(url, key).is_err(), "{url} {key}");
    }
}

#[test]
fn the_first_open_note_names_the_steps() {
    let note = std::fs::read_to_string(util::desktop_root().join(APP.first_open)).unwrap();
    for step in [
        "Applications",
        "Privacy & Security",
        "Open Anyway",
        "shasum -a 256",
    ] {
        assert!(note.contains(step), "{step}");
    }
}

/// Stand-ins for the Mac's tools, which write down the order they ran in.
#[derive(Default)]
struct Recorded {
    steps: Vec<String>,
    no_certificate: bool,
}

impl Steps for Recorded {
    fn identity(&mut self) -> Result<String, String> {
        self.steps.push("identity".into());
        match self.no_certificate {
            true => Err("no certificate".into()),
            false => Ok("Developer ID Application: Isonomic".into()),
        }
    }

    fn bundle(&mut self, sign_dry_run: bool) -> Result<bundle::Built, String> {
        self.steps.push(format!("bundle dry-run={sign_dry_run}"));
        Ok(bundle::Built {
            app: PathBuf::from("Isonomic.app"),
            targets: vec!["x86_64-apple-darwin".into(), "aarch64-apple-darwin".into()],
            bytes: 0,
            parts: Vec::new(),
        })
    }

    fn sign_app(&mut self, _app: &Path, identity: &str) -> Result<(), String> {
        self.steps.push(format!("sign app as {identity}"));
        Ok(())
    }

    fn disk_image(
        &mut self,
        _app: &Path,
        note: Option<&Path>,
        _version: &str,
        dmg: &Path,
    ) -> Result<(), String> {
        self.steps.push(match note {
            Some(_) => "disk image with the note".into(),
            None => "disk image".into(),
        });
        std::fs::write(dmg, b"image").map_err(|e| e.to_string())
    }

    fn finish_image(&mut self, dmg: &Path, _identity: &str) -> Result<bool, String> {
        self.steps
            .push("sign, notarize and staple the image".into());
        // As the real step does, this changes the file.
        std::fs::write(dmg, b"image, signed and stapled").map_err(|e| e.to_string())?;
        Ok(true)
    }
}

/// A scratch folder with a first-open note in it, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("isonomic-dist-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("note.md"), "the note").unwrap();
        Self(dir)
    }

    fn assemble(&self, steps: &mut Recorded, sign: bool) -> Result<PathBuf, String> {
        assemble(
            steps,
            &Release {
                name: APP.name,
                sign,
                version: "0.0.1",
                build: "214",
                note: (!sign).then_some(&*self.0.join("note.md")),
                updates: None,
                out: &self.0.join("release"),
            },
        )
    }

    fn manifest(&self) -> serde_json::Value {
        let text = std::fs::read_to_string(self.0.join("release/Isonomic-0.0.1-214.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_signed_release_signs_before_it_hashes() {
    let scratch = Scratch::new("signed");
    let mut steps = Recorded::default();
    let dmg = scratch.assemble(&mut steps, true).unwrap();
    assert_eq!(
        steps.steps,
        [
            "identity",
            "bundle dry-run=false",
            "sign app as Developer ID Application: Isonomic",
            "disk image",
            "sign, notarize and staple the image",
        ]
    );
    // The hash is of the image as it is handed out: signed and stapled.
    let hash = sha256_hex(b"image, signed and stapled");
    assert_eq!(sha256_hex(&std::fs::read(&dmg).unwrap()), hash);
    let manifest = scratch.manifest();
    assert_eq!(manifest["sha256"], hash.as_str());
    assert_eq!(manifest["size_bytes"], 25);
    assert_eq!(manifest["signed"], "developer-id");
    assert_eq!(manifest["notarized"], true);
    assert_eq!(manifest["architectures"][0], "x86_64");
    let beside = std::fs::read_to_string(scratch.0.join("release/Isonomic-0.0.1-214.dmg.sha256"));
    assert_eq!(beside.unwrap(), format!("{hash}  Isonomic-0.0.1-214.dmg\n"));
    // macOS opens it like any other app: there is no note to read first.
    assert!(!scratch.0.join("release").join(FIRST_OPEN_NAME).exists());
}

#[test]
fn a_signed_release_without_a_certificate_stops_before_the_build() {
    let scratch = Scratch::new("no-certificate");
    let mut steps = Recorded {
        no_certificate: true,
        ..Recorded::default()
    };
    assert_eq!(
        scratch.assemble(&mut steps, true).unwrap_err(),
        "no certificate"
    );
    assert_eq!(steps.steps, ["identity"]);
    assert!(!scratch.0.join("release").exists());
}

#[test]
fn an_unsigned_release_asks_for_no_certificate() {
    let scratch = Scratch::new("unsigned");
    let mut steps = Recorded::default();
    scratch.assemble(&mut steps, false).unwrap();
    assert_eq!(
        steps.steps,
        ["bundle dry-run=true", "disk image with the note"]
    );
    assert!(scratch.0.join("release").join(FIRST_OPEN_NAME).is_file());
    let manifest = scratch.manifest();
    assert_eq!(manifest["sha256"], sha256_hex(b"image").as_str());
    assert_eq!(manifest["signed"], "ad-hoc");
    assert_eq!(manifest["notarized"], false);
}
