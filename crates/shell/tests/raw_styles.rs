// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Outside the `ui` crate the window draws only with the library's and
//! the theme's values: no colour literal, no text sized by pixels, no
//! hand-made press cursor. This fails on a new one.

use std::path::{Path, PathBuf};

/// What may not appear outside `crates/ui`, and what to use instead.
const RAW: [(&str, &str); 5] = [
    ("rgb(", "a theme colour"),
    ("rgba(", "a theme colour"),
    ("hsla(", "a theme colour"),
    ("text_size(px(", "a text role, or a size from the ui crate"),
    ("cursor_pointer()", "pressable and press_tint"),
];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn nothing_outside_the_ui_crate_names_a_raw_colour_size_or_cursor() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in ["crates/shell/src", "bin/isonomic-desktop/src"] {
        sources(&root.join(dir), &mut files);
    }
    assert!(files.len() > 20, "the sources were not found");
    let mut said = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for (number, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            for (raw, instead) in RAW {
                // `Icon::from_rgba` builds the menu bar's picture from pixels.
                if code.contains(raw) && !code.contains(&format!("from_{raw}")) {
                    let at = file.strip_prefix(&root).unwrap_or(&file).display();
                    said.push(format!("{at}:{}: `{raw}`; use {instead}", number + 1));
                }
            }
        }
    }
    assert!(said.is_empty(), "\n{}", said.join("\n"));
}
