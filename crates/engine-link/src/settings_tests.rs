// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The app settings kept in the Capsule: kept, put back, and waited for.

use super::*;
use serde_json::json;

/// Wait for the writer: reopen until the file says what was set.
fn reopened_until(root: &Path, done: impl Fn(&FileSettings) -> bool) -> FileSettings {
    for _ in 0..200 {
        let settings = FileSettings::open(root).unwrap();
        if done(&settings) {
            return settings;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the settings never reached the disk");
}

#[test]
fn settings_survive_a_reopen_and_stay_per_app() {
    let capsule = tempfile::tempdir().unwrap();
    let settings = FileSettings::open(capsule.path()).unwrap();
    settings.set("com.isonomic.chat", "model", json!("chat-small"));
    settings.set("com.isonomic.notes", "model", json!("other"));
    assert_eq!(
        settings.get("com.isonomic.chat", "model"),
        Some(json!("chat-small"))
    );

    let again = reopened_until(capsule.path(), |s| {
        s.get("com.isonomic.notes", "model").is_some()
    });
    assert_eq!(
        again.get("com.isonomic.chat", "model"),
        Some(json!("chat-small"))
    );
    assert_eq!(
        again.get("com.isonomic.notes", "model"),
        Some(json!("other"))
    );

    again.remove("com.isonomic.chat", "model");
    let after = reopened_until(capsule.path(), |s| {
        s.get("com.isonomic.chat", "model").is_none()
    });
    assert_eq!(
        after.get("com.isonomic.notes", "model"),
        Some(json!("other"))
    );
}

#[test]
fn a_failed_write_puts_back_the_watched_setting_and_says_why() {
    let capsule = tempfile::tempdir().unwrap();
    let settings = FileSettings::open(capsule.path()).unwrap();
    let mut failures = settings
        .failures("isonomic", "settings")
        .expect("the failures");
    assert!(
        settings.failures("isonomic", "settings").is_none(),
        "given once"
    );
    settings.set("isonomic", "settings", json!("kept"));
    assert!(settings.wait_written(Duration::from_secs(5)));

    // The settings folder becomes a file: the next write fails.
    let dir = capsule.path().join(APPS_DIR);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, "in the way").unwrap();
    settings.set("isonomic", "settings", json!("lost"));
    assert!(settings.wait_written(Duration::from_secs(5)));
    let failed = futures::executor::block_on(futures::StreamExt::next(&mut failures))
        .expect("a failure");
    assert_eq!(failed.app, "isonomic");
    assert!(!failed.reason.is_empty());
    assert_eq!(failed.restored.get("settings"), Some(&json!("kept")));
    assert_eq!(failed.changes, settings.changes("isonomic", "settings"));
    assert_eq!(failed.changes, 2);
    assert_eq!(settings.get("isonomic", "settings"), Some(json!("kept")));

    // Another setting of the same app, and another app's, are left as
    // they are and not said, to be tried again.
    settings.set("isonomic", "terms", json!("accepted"));
    settings.set("com.isonomic.notes", "font", json!("serif"));
    assert!(settings.wait_written(Duration::from_secs(5)));
    assert_eq!(settings.get("isonomic", "terms"), Some(json!("accepted")));
    assert_eq!(settings.get("isonomic", "settings"), Some(json!("kept")));
    assert_eq!(
        settings.get("com.isonomic.notes", "font"),
        Some(json!("serif"))
    );
    assert!(failures.try_recv().is_err(), "nothing more said");
}

#[test]
fn a_change_that_asks_for_an_answer_is_kept_or_put_back_with_the_reason() {
    let capsule = tempfile::tempdir().unwrap();
    let settings = FileSettings::open(capsule.path()).unwrap();
    let app = "com.isonomic.notes";
    let keep = |key: &str, value| {
        futures::executor::block_on(settings.keep(app, key, value)).expect("an answer")
    };
    assert_eq!(keep("notes.size", Some(json!(14))), Ok(()));

    let dir = capsule.path().join(APPS_DIR);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, "in the way").unwrap();
    assert!(keep("notes.size", Some(json!(20))).is_err_and(|why| !why.is_empty()));
    assert_eq!(settings.get(app, "notes.size"), Some(json!(14)));
    assert!(keep("notes.size", None).is_err());
    assert_eq!(settings.get(app, "notes.size"), Some(json!(14)));
    assert!(keep("notes.wrap", Some(json!("off"))).is_err());
    assert_eq!(settings.get(app, "notes.wrap"), None);

    std::fs::remove_file(&dir).unwrap();
    assert_eq!(keep("notes.size", None), Ok(()));
    assert_eq!(settings.get(app, "notes.size"), None);
}

#[test]
fn waiting_for_writes_returns_once_they_are_tried() {
    let capsule = tempfile::tempdir().unwrap();
    let settings = FileSettings::open(capsule.path()).unwrap();
    assert!(settings.wait_written(Duration::ZERO), "nothing to wait for");
    for n in 0..20 {
        settings.set("com.isonomic.chat", "n", json!(n));
    }
    assert!(settings.wait_written(Duration::from_secs(5)));
    let again = FileSettings::open(capsule.path()).unwrap();
    assert_eq!(again.get("com.isonomic.chat", "n"), Some(json!(19)));
    assert!(!dir_has_temporary(&capsule.path().join(APPS_DIR)));
}

fn dir_has_temporary(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .unwrap()
        .any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".tmp"))
}

#[test]
fn unsafe_ids_and_bad_files_are_ignored() {
    assert_eq!(
        file_name("com.isonomic.chat").as_deref(),
        Some("com.isonomic.chat.json")
    );
    for bad in ["", "../x", "a/b", ".hidden", "Upper"] {
        assert_eq!(file_name(bad), None, "{bad}");
    }
    let capsule = tempfile::tempdir().unwrap();
    let dir = capsule.path().join(APPS_DIR);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("com.isonomic.chat.json"), "not json").unwrap();
    let settings = FileSettings::open(capsule.path()).unwrap();
    assert_eq!(settings.get("com.isonomic.chat", "model"), None);
}
