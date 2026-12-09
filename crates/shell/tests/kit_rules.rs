// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window draws with Isonomic UI's components and tokens only: these
//! checks read the sources of `shell` and the window's binary and fail on a
//! pattern the kit replaces. Each rule names what to use instead.

use std::path::{Path, PathBuf};

/// A pattern that must not appear, and what replaces it.
const RULES: &[(&str, &str)] = &[
    (
        "cursor_pointer()",
        "a pressable surface uses `PressableExt::pressable` and `PressTintExt::press_tint`",
    ),
    (
        "PointingHand",
        "a pressable surface uses `PressableExt::pressable` and `PressTintExt::press_tint`",
    ),
    (
        "text_size(px(",
        "text is sized by the kit's text roles, or onboarding's `OnboardingText` pairs",
    ),
    ("rgb(0x", "colours come from the theme"),
    ("rgba(0x", "colours come from the theme"),
    ("hsla(", "colours come from the theme"),
];

fn sources(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, into);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            into.push(path);
        }
    }
}

#[test]
fn the_window_uses_the_kit_for_what_it_offers() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    sources(&root.join("src"), &mut files);
    sources(&root.join("../../bin/isonomic-desktop/src"), &mut files);
    assert!(files.len() > 20, "the sources were found");
    let mut found = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        for (n, line) in text.lines().enumerate() {
            for (pattern, instead) in RULES {
                if line.contains(pattern) && !line.trim_start().starts_with("//") {
                    found.push(format!(
                        "{}:{}: {pattern}: {instead}",
                        file.display(),
                        n + 1
                    ));
                }
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}
