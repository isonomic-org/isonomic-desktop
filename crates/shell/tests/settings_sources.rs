// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings is drawn with the library's parts only: no colour, size or
//! duration of its own, no hand-made press target, no text sized by pixel,
//! and the word is "sandbox" throughout.

use std::path::{Path, PathBuf};

/// What no Settings source may hold, and why.
const BARRED: &[(&str, &str)] = &[
    ("rgb(", "a colour literal"),
    ("rgba(", "a colour literal"),
    ("hsla(", "a colour literal"),
    ("Hsla {", "a colour literal"),
    ("px(", "a size of its own"),
    ("rems(", "a size of its own"),
    ("Duration::", "a duration of its own"),
    ("cursor_pointer", "a hand-made press target"),
    ("text_size(", "text sized by hand"),
    ("cubic_bezier", "an easing of its own"),
];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("the folder reads") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

fn settings_sources() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/settings");
    let mut found = Vec::new();
    sources(&root, &mut found);
    assert!(found.len() > 5, "the Settings sources are found");
    found
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path).expect("the source reads");
            (path, text)
        })
        .collect()
}

#[test]
fn settings_holds_no_look_of_its_own() {
    let mut wrong = Vec::new();
    for (path, text) in settings_sources() {
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            for (barred, why) in BARRED {
                if code.contains(barred) {
                    wrong.push(format!("{}:{}: {why}", path.display(), n + 1));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn settings_says_sandbox() {
    for (path, text) in settings_sources() {
        for (n, line) in text.to_lowercase().lines().enumerate() {
            for word in line.split(|c: char| !c.is_alphanumeric()) {
                assert!(
                    !matches!(word, "cell" | "cells"),
                    "{}:{}: say sandbox",
                    path.display(),
                    n + 1
                );
            }
        }
    }
}

#[test]
fn settings_ids_come_from_one_place() {
    for (path, text) in settings_sources() {
        for (n, line) in text.lines().enumerate() {
            assert!(
                !line.contains("(\"settings-"),
                "{}:{}: build the id with settings::ids",
                path.display(),
                n + 1
            );
        }
    }
}

#[test]
fn every_settings_source_is_small_and_carries_its_notice() {
    for (path, text) in settings_sources() {
        assert!(text.len() < 20 * 1024, "{} is too large", path.display());
        assert!(
            text.starts_with(
                "// Copyright 2026 Anud Inc.\n// SPDX-License-Identifier: GPL-3.0-or-later\n"
            ),
            "{}",
            path.display()
        );
    }
}
