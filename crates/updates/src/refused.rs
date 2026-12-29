// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The release that was downloaded and then refused: its size or SHA-256
//! was wrong, it could not be unpacked, or its signature did not verify.
//!
//! The same file would be refused the same way, so it is not downloaded
//! again at every check and every launch: one note in the downloads
//! folder names the release and when it was refused, and that release is
//! left alone for [`RETRY_AFTER`]. After that it is tried once more, in
//! case what was wrong was passing (a full disk, a file still being
//! published). A release with another SHA-256 is not held back by it.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::json;

use crate::feed::Release;

/// How long a refused release is left alone.
pub const RETRY_AFTER: Duration = Duration::from_secs(24 * 3600);
/// The note's file name in the downloads folder.
pub const NOTE: &str = "refused.json";

/// The note, in the downloads folder `folder`.
pub struct Refused {
    folder: PathBuf,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl Refused {
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            folder: folder.to_path_buf(),
        }
    }

    fn path(&self) -> PathBuf {
        self.folder.join(NOTE)
    }

    /// Note that `release` was refused just now, and why.
    pub fn note(&self, release: &Release, why: &str) {
        let note = json!({
            "version": release.version,
            "build": release.build,
            "sha256": release.sha256,
            "at": now(),
            "why": why,
        });
        let written = std::fs::create_dir_all(&self.folder)
            .and_then(|()| std::fs::write(self.path(), note.to_string()));
        if let Err(error) = written {
            reports::log::line(&format!("update: refusal not noted ({})", error.kind()));
        }
    }

    /// Why `release` was refused, if it was less than [`RETRY_AFTER`]
    /// ago; `None` when it may be tried again.
    pub fn recently(&self, release: &Release) -> Option<String> {
        let text = std::fs::read_to_string(self.path()).ok()?;
        let note = serde_json::from_str::<serde_json::Value>(&text).ok()?;
        let same = note["sha256"].as_str() == Some(release.sha256.as_str());
        // A note from the future (the clock was set back) holds nothing.
        let age = note["at"].as_u64().and_then(|at| now().checked_sub(at));
        let held = same && age.is_some_and(|age| age < RETRY_AFTER.as_secs());
        held.then(|| note["why"].as_str().unwrap_or_default().to_string())
    }

    /// A release was staged: nothing is held back any more, and the
    /// folder goes if the note was all it held.
    pub fn forget(&self) {
        let _ = std::fs::remove_file(self.path());
        let _ = std::fs::remove_dir(&self.folder);
    }

    /// Empty the downloads folder of everything but the note, and remove
    /// the folder when nothing is left in it.
    pub fn clear_downloads(&self) {
        let Ok(entries) = std::fs::read_dir(&self.folder) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            if entry.file_name() == NOTE {
                continue;
            }
            let path = entry.path();
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            let _ = match is_dir {
                true => std::fs::remove_dir_all(path),
                false => std::fs::remove_file(path),
            };
        }
        // Fails, as it should, while the note is there.
        let _ = std::fs::remove_dir(&self.folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::Feed;

    fn release(sha256: &str) -> Release {
        let entry = json!({
            "name": "Isonomic", "version": "0.9.1", "build": "231",
            "file": "Isonomic-0.9.1-231-linux-x86_64.tar.gz", "size_bytes": 9,
            "sha256": sha256, "os": "linux", "architectures": ["x86_64"],
        });
        let feed = crate::feed::document(vec![entry]);
        Feed::parse(feed.as_bytes()).unwrap().releases[0].clone()
    }

    #[test]
    fn a_missing_or_blank_reason_still_holds_the_release_after_restart() {
        let dir = tempfile::tempdir().unwrap();
        let bad = release(&"a".repeat(64));
        for reason in [None, Some(""), Some("  ")] {
            let mut note = json!({"sha256": bad.sha256, "at": now()});
            if let Some(reason) = reason {
                note["why"] = json!(reason);
            }
            std::fs::write(dir.path().join(NOTE), note.to_string()).unwrap();
            let reopened = Refused::in_folder(dir.path());
            let why = reopened.recently(&bad).expect("release still held");
            assert_eq!(
                crate::not_installed("231", &why),
                "Isonomic 231 was not installed. Isonomic will try again later."
            );
        }
    }

    #[test]
    fn a_refused_release_is_left_alone_for_a_day_and_no_other_is() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("updates");
        let refused = Refused::in_folder(&folder);
        let (bad, other) = (release(&"a".repeat(64)), release(&"b".repeat(64)));
        assert_eq!(refused.recently(&bad), None);

        refused.note(&bad, "the download could not be unpacked");
        assert_eq!(
            refused.recently(&bad).as_deref(),
            Some("the download could not be unpacked")
        );
        assert_eq!(refused.recently(&other), None);

        // The download goes; the note stays, and so its folder.
        std::fs::write(folder.join("a.tar.gz"), "x").unwrap();
        std::fs::create_dir(folder.join("left")).unwrap();
        refused.clear_downloads();
        let left: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, [NOTE]);

        // A day on, or with the clock set back, it is tried again.
        let at = |seconds: u64| {
            let text = std::fs::read_to_string(folder.join(NOTE)).unwrap();
            let mut note: serde_json::Value = serde_json::from_str(&text).unwrap();
            note["at"] = json!(seconds);
            std::fs::write(folder.join(NOTE), note.to_string()).unwrap();
        };
        at(now() - RETRY_AFTER.as_secs());
        assert_eq!(refused.recently(&bad), None);
        at(now() + 3600);
        assert_eq!(refused.recently(&bad), None);
        at(now() - 60);
        assert_eq!(
            refused.recently(&bad).as_deref(),
            Some("the download could not be unpacked")
        );

        // Staged at last: forgotten, and the empty folder goes.
        refused.forget();
        assert_eq!(refused.recently(&bad), None);
        assert!(!folder.exists());
    }
}
