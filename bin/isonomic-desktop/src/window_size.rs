// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's last size, kept in the Capsule's `settings/window.json`, so
//! it opens as the person left it. Read once before the window opens;
//! written by one thread once a resize has settled, so a drag writes the
//! file once and the last size is the one kept.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use serde_json::json;
use ui::{px, size, Pixels, Size};

fn file(root: &Path) -> PathBuf {
    root.join("settings").join("window.json")
}

/// The size last kept, if any reads back as a usable size.
pub fn load(root: &Path) -> Option<Size<Pixels>> {
    let text = std::fs::read_to_string(file(root)).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let (w, h) = (value["width"].as_f64()?, value["height"].as_f64()?);
    (w >= 200.0 && h >= 200.0).then(|| size(px(w as f32), px(h as f32)))
}

/// Keep `kept` as the last size. A write that fails is only logged.
pub fn save(root: &Path, kept: Size<Pixels>) {
    let path = file(root);
    let temporary = path.with_extension("json.tmp");
    let value = json!({ "width": f32::from(kept.width), "height": f32::from(kept.height) });
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        // By rename: a crash mid-write leaves the size kept before.
        .and_then(|_| std::fs::write(&temporary, value.to_string()))
        .and_then(|_| std::fs::rename(&temporary, &path));
    if let Err(error) = written {
        reports::log::line(&format!("window size not kept: {}", error.kind()));
    }
}

/// Keeps the window's size as it changes: one thread, which writes the
/// newest size once no other has followed it for the settle time.
pub struct Keeper(mpsc::Sender<Size<Pixels>>);

impl Keeper {
    pub fn start(root: &Path) -> Self {
        Self::settling(root, ui::tokens::window_size_settle())
    }

    fn settling(root: &Path, settle: Duration) -> Self {
        let (sizes, changed) = mpsc::channel::<Size<Pixels>>();
        let root = root.to_path_buf();
        let writer = std::thread::Builder::new().name("window-size".into());
        let started = writer.spawn(move || {
            // Ends when the window, and with it the sender, is gone.
            while let Ok(mut newest) = changed.recv() {
                loop {
                    match changed.recv_timeout(settle) {
                        Ok(newer) => newest = newer,
                        Err(RecvTimeoutError::Timeout) => break save(&root, newest),
                        Err(RecvTimeoutError::Disconnected) => return save(&root, newest),
                    }
                }
            }
        });
        if let Err(error) = started {
            reports::log::line(&format!("window size will not be kept: {}", error.kind()));
        }
        Self(sizes)
    }

    /// The window is now `size`. Never blocks.
    pub fn keep(&self, size: Size<Pixels>) {
        let _ = self.0.send(size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_keeps_its_last_size_and_leaves_no_half_written_file() {
        let root = tempfile::tempdir().unwrap();
        let keeper = Keeper::settling(root.path(), Duration::from_millis(20));
        for width in [900., 1000., 1100.] {
            keeper.keep(size(px(width), px(700.)));
        }
        // Dropping the keeper ends the writer, which keeps the last size.
        drop(keeper);
        let last = Some(size(px(1100.), px(700.)));
        for _ in 0..500 {
            if load(root.path()) == last {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(load(root.path()), last);
        let left: Vec<_> = std::fs::read_dir(root.path().join("settings"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["window.json"]);
    }

    #[test]
    fn a_size_is_written_once_the_resize_settles() {
        let root = tempfile::tempdir().unwrap();
        let keeper = Keeper::settling(root.path(), Duration::from_millis(20));
        keeper.keep(size(px(800.), px(600.)));
        keeper.keep(size(px(820.), px(640.)));
        let settled = Some(size(px(820.), px(640.)));
        for _ in 0..500 {
            if load(root.path()) == settled {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(load(root.path()), settled);
        drop(keeper);
    }

    #[test]
    fn a_size_is_kept_and_read_back_and_nonsense_is_not() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(load(root.path()), None);
        save(root.path(), size(px(1280.), px(800.)));
        assert_eq!(load(root.path()), Some(size(px(1280.), px(800.))));
        std::fs::write(file(root.path()), r#"{"width": 10, "height": 10}"#).unwrap();
        assert_eq!(load(root.path()), None);
    }
}
