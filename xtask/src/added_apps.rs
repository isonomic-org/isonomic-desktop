// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The list `cargo xtask with-apps` reads, and the `crates/more-apps` it
//! writes from it.
//!
//! ```json
//! { "apps": [ {
//!     "repository": "notes",
//!     "commit": "the full commit",
//!     "crate": "crates/notes",
//!     "type": "notes::Notes",
//!     "at_start": true,
//!     "mac_features": ["speech"],
//!     "usage": { "NSMicrophoneUsageDescription": "Notes listens while you dictate." }
//! } ] }
//! ```
//!
//! `type` is the app itself, in the crate at `crate`. The last three may be
//! left out: build it as the window opens, features only the Mac build
//! turns on, and why macOS is asked for something (`added.rs`).

use std::path::Path;

use serde_json::Value;

/// One app of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddedApp {
    pub repository: String,
    pub commit: String,
    folder: String,
    app: String,
    at_start: bool,
    mac_features: Vec<String>,
    usage: Vec<(String, String)>,
}

/// What the build checks out beside this repository for itself.
const OURS: [&str; 8] = [
    "isonomic-desktop",
    "isonomic-sdk",
    "isonomic-ui",
    "isonomic-chat",
    "isonomic-capsule",
    "isonomic-account",
    "isonomic-id",
    "isonomic-inference",
];
const KEYS: [&str; 7] = [
    "repository",
    "commit",
    "crate",
    "type",
    "at_start",
    "mac_features",
    "usage",
];

pub fn parse(text: &str) -> Result<Vec<AddedApp>, String> {
    let list: Value = serde_json::from_str(text).map_err(|e| format!("the list: {e}"))?;
    let apps = list["apps"].as_array().ok_or("the list has no \"apps\"")?;
    let apps: Vec<AddedApp> = apps.iter().map(one).collect::<Result<_, _>>()?;
    for (at, app) in apps.iter().enumerate() {
        let name = &app.repository;
        if apps[..at]
            .iter()
            .any(|other| other.repository.eq_ignore_ascii_case(name))
        {
            return Err(format!("{name} is in the list twice"));
        }
    }
    crate::added::lines_of(&usage(&apps))?;
    Ok(apps)
}

fn one(value: &Value) -> Result<AddedApp, String> {
    let entry = value.as_object().ok_or("an app in the list is not {…}")?;
    let name = entry.get("repository").and_then(Value::as_str);
    let name = name.ok_or("an app in the list has no \"repository\"")?;
    let wrong = |key: &str| format!("{name}: \"{key}\" is missing or not what it should be");
    if let Some(key) = entry.keys().find(|key| !KEYS.contains(&key.as_str())) {
        return Err(format!("{name}: \"{key}\" is not known"));
    }
    // Every value goes into a path, a manifest or source: plain ones only.
    let plain = |key: &str, more: &str| {
        let text = entry.get(key).and_then(Value::as_str);
        text.filter(|text| only(text, more))
            .map(str::to_owned)
            .ok_or_else(|| wrong(key))
    };
    let repository = plain("repository", "-_")?;
    // A Mac's disk takes both spellings for one folder.
    if OURS.iter().any(|ours| ours.eq_ignore_ascii_case(name)) {
        return Err(format!("{name} is part of the window already"));
    }
    let commit = plain("commit", "")?.to_ascii_lowercase();
    if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(wrong("commit"));
    }
    let mac_features = match entry.get("mac_features") {
        None => Vec::new(),
        Some(features) => features
            .as_array()
            .and_then(|all| all.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
            .filter(|all| all.iter().all(|feature| only(feature, "-_")))
            .map(|all| all.into_iter().map(str::to_owned).collect())
            .ok_or_else(|| wrong("mac_features"))?,
    };
    let usage = match entry.get("usage") {
        None => Vec::new(),
        Some(usage) => usage
            .as_object()
            .and_then(|all| {
                let line = |(key, text): (&String, &Value)| {
                    let text = text.as_str().filter(|text| !text.contains('\n'))?;
                    Some((key.clone(), text.to_owned()))
                };
                all.iter().map(line).collect::<Option<Vec<_>>>()
            })
            .ok_or_else(|| wrong("usage"))?,
    };
    Ok(AddedApp {
        repository,
        commit,
        folder: plain("crate", "-_/")?,
        app: plain("type", "_:<>")?,
        at_start: match entry.get("at_start") {
            None => false,
            Some(value) => value.as_bool().ok_or_else(|| wrong("at_start"))?,
        },
        mac_features,
        usage,
    })
}

/// Letters, digits and what `more` allows; not empty.
fn only(text: &str, more: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || more.contains(c);
    !text.is_empty() && !text.starts_with(['-', '/']) && text.chars().all(fits)
}

fn usage(apps: &[AddedApp]) -> String {
    let lines = apps.iter().flat_map(|app| &app.usage);
    lines.map(|(key, why)| format!("{key} = {why}\n")).collect()
}

/// Write the crate in `folder`, for the apps checked out in `work`.
pub fn write(apps: &[AddedApp], work: &Path, folder: &Path) -> Result<(), String> {
    let read = |path: &Path| {
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let packages = apps
        .iter()
        .map(|app| {
            let path = work.join(&app.repository).join(&app.folder);
            let manifest = read(&path.join("Cargo.toml"))?;
            package(&manifest).ok_or(format!("{} is not a package", path.display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let manifest = manifest(&read(&folder.join("Cargo.toml"))?, apps, &packages)?;
    for (file, text) in [
        ("Cargo.toml", manifest),
        ("src/lib.rs", source(apps)),
        ("usage.txt", usage(apps)),
    ] {
        let path = folder.join(file);
        std::fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

/// The package's name in its manifest.
fn package(manifest: &str) -> Option<String> {
    let table = manifest.split("[package]").nth(1)?;
    let table = table.split("\n[").next()?;
    let value = table.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "name").then(|| value.trim().trim_matches('"').to_owned())
    })?;
    only(&value, "-_").then_some(value)
}

/// `empty`, the crate's manifest here, with the apps among what it needs.
fn manifest(empty: &str, apps: &[AddedApp], packages: &[String]) -> Result<String, String> {
    const NEXT: &str = "\n[dev-dependencies]\n";
    let (before, after) = empty
        .split_once(NEXT)
        .ok_or("crates/more-apps/Cargo.toml has no [dev-dependencies]")?;
    let (mut all, mut mac) = (String::new(), String::new());
    for (app, package) in apps.iter().zip(packages) {
        let path = format!("../../../{}/{}", app.repository, app.folder);
        all += &format!("{package} = {{ path = \"{path}\" }}\n");
        if !app.mac_features.is_empty() {
            let features = &app.mac_features;
            mac += &format!("{package} = {{ path = \"{path}\", features = {features:?} }}\n");
        }
    }
    if !mac.is_empty() {
        mac.insert_str(0, "\n[target.'cfg(target_os = \"macos\")'.dependencies]\n");
    }
    Ok(format!("{before}{all}{mac}{NEXT}{after}"))
}

fn source(apps: &[AddedApp]) -> String {
    let each = |line: &dyn Fn(&AddedApp) -> String| -> String {
        apps.iter()
            .map(|app| format!("        {},\n", line(app)))
            .collect()
    };
    let registered = each(&|app| format!("isonomic_app::register::<{}>()", app.app));
    let crates = each(&|app| format!("of::<{}>()", app.app));
    let at_start: String = apps
        .iter()
        .filter(|app| app.at_start)
        .map(|app| format!("        id::<{}>(),\n", app.app))
        .collect();
    format!(
        "// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Written by `cargo xtask with-apps`; the next run writes it again.
#![allow(dead_code)]

use isonomic_app::{{App, Registration}};
use reports::panic::AppCrate;

fn id<A: App>() -> String {{
    A::manifest().id
}}

fn of<A: App>() -> AppCrate {{
    AppCrate {{
        prefix: reports::panic::crate_of::<A>(),
        id: id::<A>(),
        version: A::manifest().version,
    }}
}}

pub fn apps() -> Vec<Registration> {{
    vec![
{registered}    ]
}}

pub fn app_crates() -> Vec<AppCrate> {{
    vec![
{crates}    ]
}}

pub fn at_start() -> Vec<String> {{
    vec![
{at_start}    ]
}}
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"{ "apps": [
        { "repository": "notes", "commit": "0123456789abcdef0123456789abcdef01234567",
          "crate": "crates/notes", "type": "notes::Notes", "at_start": true,
          "mac_features": ["speech"],
          "usage": { "NSMicrophoneUsageDescription": "Notes listens while you dictate." } },
        { "repository": "maps", "commit": "76543210fedcba9876543210fedcba9876543210",
          "crate": "app", "type": "maps::Maps<maps::Plain>" }
    ] }"#;

    #[test]
    fn a_crate_is_written_for_the_apps_in_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let make = |path: &str, text: &str| {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        make(
            "notes/crates/notes/Cargo.toml",
            "[package]\nname = \"notes-app\"\n",
        );
        make(
            "maps/app/Cargo.toml",
            "[package]\nversion = \"1\"\nname = \"maps\"\n",
        );
        let empty = crate::util::desktop_root().join("crates/more-apps/Cargo.toml");
        make("more/Cargo.toml", &std::fs::read_to_string(empty).unwrap());
        make("more/src/lib.rs", "");
        let more = dir.path().join("more");
        write(&parse(LIST).unwrap(), dir.path(), &more).unwrap();

        let read = |file: &str| std::fs::read_to_string(more.join(file)).unwrap();
        let (manifest, source) = (read("Cargo.toml"), read("src/lib.rs"));
        let shipped = manifest.split("[dev-dependencies]").next().unwrap();
        let (all, mac) = shipped.split_once("[target.").unwrap();
        assert!(all.contains("\nnotes-app = { path = \"../../../notes/crates/notes\" }\n"));
        assert!(all.contains("\nmaps = { path = \"../../../maps/app\" }\n"));
        assert!(mac.contains("features = [\"speech\"]") && !mac.contains("maps"));
        assert!(source.contains("isonomic_app::register::<maps::Maps<maps::Plain>>()"));
        assert_eq!(source.matches("id::<notes::Notes>()").count(), 1);
        assert!(!source.contains(" id::<maps"));
        let why = "NSMicrophoneUsageDescription = Notes listens while you dictate.\n";
        assert_eq!(read("usage.txt"), why);
    }

    #[test]
    fn a_list_with_something_wrong_is_refused() {
        for (from, to) in [
            ("\"maps\"", "\"notes\""),
            ("\"maps\"", "\"Isonomic-SDK\""),
            ("\"maps\"", "\"../maps\""),
            ("7654", "765"),
            ("7654", "765g"),
            ("\"app\"", "\"../app\""),
            ("\"app\"", "\"/app\""),
            ("maps::Maps<", "maps::Maps;<"),
            ("\"at_start\": true", "\"at_start\": 1"),
            ("\"at_start\"", "\"start\""),
            ("\"speech\"", "\"a\\\"b\""),
            ("NSMicrophone", "NSCamera"),
            ("dictate.", "dictate.\\nx = y"),
            ("\"apps\"", "\"app\""),
        ] {
            assert!(LIST.contains(from), "{from}");
            assert!(parse(&LIST.replace(from, to)).is_err(), "{from} to {to}");
        }
    }
}
