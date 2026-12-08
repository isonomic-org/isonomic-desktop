// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The 3D models onboarding bundles are the ones `assets/onboarding/
//! models.sha256` names: no file more or less, each one's bytes unchanged,
//! every computer with its logo, and each from the place in the 3D
//! repository its line says. An older model put back fails here.
//!
//! The last of these needs the 3D repository, which a build does not
//! have, so it is ignored by default. With a checkout of it:
//!
//! ```text
//! ISONOMIC_3D_DIR=<checkout> cargo test -p device3d --test bundled_models -- --ignored
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use device3d::Model;
use sha2::{Digest, Sha256};

const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/onboarding");
/// Where the 3D repository is checked out, for the ignored test.
const CHECKOUT: &str = "ISONOMIC_3D_DIR";

struct Entry {
    sha256: String,
    mark: String,
    /// The last commit of the 3D repository to change the model.
    commit: String,
    /// The model's path in the 3D repository.
    source: String,
}

struct Manifest {
    /// The commit of the 3D repository the models are taken at.
    pin: String,
    entries: BTreeMap<String, Entry>,
}

fn manifest() -> Manifest {
    let text = std::fs::read_to_string(Path::new(ASSETS).join("models.sha256"))
        .expect("read models.sha256");
    let mut pin = None;
    let mut entries = BTreeMap::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if let ["pin", commit] = fields[..] {
            assert!(pin.replace(commit.to_owned()).is_none(), "two pins");
            continue;
        }
        let [sha256, mark, commit, path, source] = fields[..] else {
            panic!("a manifest line has five fields: {line:?}");
        };
        assert!(["logo", "-"].contains(&mark), "{path}: mark {mark:?}");
        let entry = Entry {
            sha256: sha256.to_owned(),
            mark: mark.to_owned(),
            commit: commit.to_owned(),
            source: source.to_owned(),
        };
        assert!(
            entries.insert(path.to_owned(), entry).is_none(),
            "{path} is listed twice"
        );
    }
    Manifest {
        pin: pin.expect("the manifest has a pin line"),
        entries,
    }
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

fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn has_logo(bytes: &[u8]) -> bool {
    let model = Model::read(bytes).expect("a model file");
    model.parts.iter().any(|part| part.name.ends_with("_logo"))
}

#[test]
fn the_manifest_names_every_bundled_model_and_no_other() {
    let listed: Vec<String> = manifest().entries.into_keys().collect();
    let present: Vec<String> = bundled().into_keys().collect();
    assert_eq!(listed, present);
}

#[test]
fn every_bundled_model_is_the_pinned_one() {
    let manifest = manifest().entries;
    for (name, bytes) in bundled() {
        let pinned = &manifest[&name].sha256;
        assert_eq!(&sha256(&bytes), pinned, "{name} is not the pinned file");
    }
}

/// Whether the model at `name` is a computer's.
fn is_computer(name: &str) -> bool {
    name.starts_with("macs/") || name.starts_with("macbook-")
}

#[test]
fn every_computer_carries_its_logo() {
    let manifest = manifest().entries;
    for (name, bytes) in bundled() {
        let marked = manifest[&name].mark == "logo";
        assert_eq!(marked, is_computer(&name), "{name}: its mark");
        if marked {
            assert!(has_logo(&bytes), "{name} has no logo");
        }
    }
}

fn is_commit(id: &str, least: usize) -> bool {
    let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    (least..=40).contains(&id.len()) && id.chars().all(hex)
}

/// The folder of the 3D repository a bundled model's source is in, and
/// the source's own folder there where the bundled name settles it.
fn expected_source(name: &str) -> (&'static str, Option<String>) {
    let stem = name.strip_suffix(".glb").expect("a model's name");
    let folder = |stem: &str| Some(stem.replace('-', "_"));
    if let Some(enclosure) = stem.strip_prefix("macs/") {
        ("apple", folder(enclosure))
    } else if is_computer(name) {
        ("apple", None)
    } else if stem.starts_with("drive-") {
        ("drives", folder(stem))
    } else if stem.starts_with("pill-") {
        ("pills", folder(stem))
    } else {
        ("onboarding", None)
    }
}

#[test]
fn every_line_says_where_its_model_came_from() {
    let manifest = manifest();
    assert!(is_commit(&manifest.pin, 40), "pin {:?}", manifest.pin);
    let mut sources = BTreeSet::new();
    for (name, entry) in &manifest.entries {
        assert!(
            is_commit(&entry.commit, 7),
            "{name}: commit {:?}",
            entry.commit
        );
        let parts: Vec<&str> = entry.source.split('/').collect();
        let ["assets", group, folder, "model.glb"] = parts[..] else {
            panic!("{name}: source {:?}", entry.source);
        };
        let (expected_group, expected_folder) = expected_source(name);
        assert_eq!(group, expected_group, "{name}: source {:?}", entry.source);
        if let Some(expected) = expected_folder {
            assert_eq!(folder, expected, "{name}: source {:?}", entry.source);
        }
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        assert!(!folder.is_empty() && folder.chars().all(plain), "{name}");
        assert!(sources.insert(&entry.source), "{name}: a source used twice");
    }
}

/// What `git` in the 3D repository's checkout answers.
fn git(checkout: &Path, arguments: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .arg("-C")
        .arg(checkout)
        .args(arguments)
        .output()
        .expect("run git");
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {arguments:?}: {said}");
    output.stdout
}

#[test]
#[ignore = "needs a checkout of the 3D repository, named by ISONOMIC_3D_DIR"]
fn every_line_matches_the_3d_repository() {
    let checkout = std::env::var_os(CHECKOUT).expect("ISONOMIC_3D_DIR is set");
    let checkout = Path::new(&checkout);
    let manifest = manifest();
    let pin = &manifest.pin;
    let at_pin = git(checkout, &["rev-parse", &format!("{pin}^{{commit}}")]);
    assert_eq!(String::from_utf8_lossy(&at_pin).trim(), pin, "the pin");
    for (name, entry) in &manifest.entries {
        let source = &entry.source;
        let theirs = git(checkout, &["cat-file", "blob", &format!("{pin}:{source}")]);
        assert_eq!(sha256(&theirs), entry.sha256, "{name} is not {source}");
        let last = git(checkout, &["log", "-1", "--format=%H", pin, "--", source]);
        let last = String::from_utf8_lossy(&last);
        let (last, commit) = (last.trim(), &entry.commit);
        assert!(
            last.starts_with(commit.as_str()),
            "{name}: {last}, not {commit}"
        );
    }
}
