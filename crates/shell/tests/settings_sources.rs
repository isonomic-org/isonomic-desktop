// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings is drawn with the library's parts only: no colour, size or
//! duration of its own, no hand-made press target, no text sized by pixel,
//! and the word is "sandbox" throughout.

use std::path::{Path, PathBuf};

use shell::apps::LINEUP;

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
fn settings_knows_no_app_by_name() {
    let mut wrong = Vec::new();
    for (path, text) in settings_sources() {
        // What a file's own tests say is made up.
        let code = text.split("#[cfg(test)]").next().unwrap_or_default();
        for (n, line) in code.lines().enumerate() {
            let line = line.split("//").next().unwrap_or_default();
            for place in LINEUP {
                if line.contains(place.id) || line.contains(&format!("\"{}\"", place.name)) {
                    wrong.push(format!("{}:{}: {}", path.display(), n + 1, place.name));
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

/// Names that start like an id but are not one: the library's icons.
const NOT_IDS: &[&str] = &["\"settings-adjust\""];

/// Why `code` (one line, comments cut) holds a Settings id built by hand,
/// if it does: any text that starts `settings-`, `settings.` or
/// `settings_`, whether it is passed straight on, built with `format!` or
/// kept in a variable first, or an id put together from `ids::AREA`.
fn hand_made_id(code: &str) -> Option<&'static str> {
    let mut rest = code;
    while let Some(at) = rest.find("\"settings") {
        let after = &rest[at + "\"settings".len()..];
        let named = NOT_IDS.iter().any(|name| rest[at..].starts_with(name));
        if !named && after.starts_with(['-', '.', '_']) {
            return Some("an id written out by hand");
        }
        rest = after;
    }
    let built = code.contains("format!") || code.contains("concat!") || code.contains("+ \"");
    if built && (code.contains("AREA") || code.contains("\"settings\"")) {
        return Some("an id put together by hand");
    }
    None
}

#[test]
fn the_id_guard_catches_every_way_of_writing_one() {
    for bad in [
        r#"Button::new("settings-models-remove")"#,
        r#"let id = "settings.models.remove";"#,
        r#".id(format!("settings-{key}-remove"))"#,
        r#".id(format!("settings.{key}.remove"))"#,
        r#"ElementId::from(SharedString::from(r"settings.models"))"#,
        r#"let id: SharedString = format!("{}.{key}", ids::AREA).into();"#,
        r#"let id = format!("{}.{key}", "settings");"#,
    ] {
        assert!(hand_made_id(bad).is_some(), "{bad}");
    }
    for good in [
        r#"Button::new(ids::part(&id, "retry"))"#,
        r#"pub const KEY: &str = "settings";"#,
        r#".icon(icons::icon("settings"))"#,
        r#""settings-adjust","#,
        r#"let id = ids::control(key, "remove");"#,
    ] {
        assert_eq!(hand_made_id(good), None, "{good}");
    }
}

#[test]
fn settings_ids_come_from_one_place() {
    let mut wrong = Vec::new();
    for (path, text) in settings_sources() {
        if path.ends_with("settings/ids.rs") {
            continue;
        }
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            if let Some(why) = hand_made_id(code) {
                wrong.push(format!(
                    "{}:{}: {why}; build it with settings::ids",
                    path.display(),
                    n + 1
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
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
