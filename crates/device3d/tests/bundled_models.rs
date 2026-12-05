// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The 3D models onboarding bundles are the ones `assets/onboarding/
//! models.sha256` names: no file more or less, each one's bytes unchanged,
//! and each computer's logo there or not as the manifest says.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use device3d::Model;
use sha2::{Digest, Sha256};

const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/onboarding");

struct Entry {
    sha256: String,
    mark: String,
}

fn manifest() -> BTreeMap<String, Entry> {
    let text = std::fs::read_to_string(Path::new(ASSETS).join("models.sha256"))
        .expect("read models.sha256");
    let mut entries = BTreeMap::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [sha256, mark, _commit, path] = fields[..] else {
            panic!("a manifest line has four fields: {line:?}");
        };
        assert!(
            ["logo", "no-logo", "-"].contains(&mark),
            "unknown mark {mark:?} for {path}"
        );
        let entry = Entry {
            sha256: sha256.to_owned(),
            mark: mark.to_owned(),
        };
        assert!(
            entries.insert(path.to_owned(), entry).is_none(),
            "{path} is listed twice"
        );
    }
    entries
}

fn models(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read the assets folder") {
        let path = entry.expect("a folder entry").path();
        if path.is_dir() {
            models(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "glb") {
            found.push(path);
        }
    }
}

fn bundled() -> BTreeMap<String, Vec<u8>> {
    let mut found = Vec::new();
    models(Path::new(ASSETS), &mut found);
    found
        .into_iter()
        .map(|path| {
            let name = path
                .strip_prefix(ASSETS)
                .expect("under the assets folder")
                .to_string_lossy()
                .replace('\\', "/");
            (name, std::fs::read(&path).expect("read a model"))
        })
        .collect()
}

fn has_logo(bytes: &[u8]) -> bool {
    let model = Model::read(bytes).expect("a model file");
    model.parts.iter().any(|part| part.name.ends_with("_logo"))
}

#[test]
fn the_manifest_names_every_bundled_model_and_no_other() {
    let listed: Vec<String> = manifest().into_keys().collect();
    let present: Vec<String> = bundled().into_keys().collect();
    assert_eq!(listed, present);
}

#[test]
fn every_bundled_model_is_the_pinned_one() {
    let manifest = manifest();
    for (name, bytes) in bundled() {
        let digest = Sha256::digest(&bytes);
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(hex, manifest[&name].sha256, "{name} is not the pinned file");
    }
}

#[test]
fn each_computer_has_its_logo_as_the_manifest_says() {
    let manifest = manifest();
    for (name, bytes) in bundled() {
        let mark = manifest[&name].mark.as_str();
        if mark != "-" {
            assert_eq!(
                has_logo(&bytes),
                mark == "logo",
                "{name}: manifest says {mark}"
            );
        }
    }
}

/// The target: every computer carries its logo. Ignored while the devices
/// repository's models of some enclosures have none; run it with
/// `--ignored` to list them.
#[test]
#[ignore = "some bundled computers have no logo yet; see window/status.md"]
fn every_computer_carries_its_logo() {
    let missing: Vec<String> = manifest()
        .into_iter()
        .filter(|(_, entry)| entry.mark == "no-logo")
        .map(|(name, _)| name)
        .collect();
    assert!(missing.is_empty(), "no logo: {missing:?}");
}
