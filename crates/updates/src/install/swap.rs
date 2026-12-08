// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The click's part of an install: the staged release renamed into the
//! installed copy's place, undone if a rename fails, and put back at the
//! next launch if it was cut short.

use std::ffi::OsString;
use std::path::PathBuf;

use super::{Install, STAGING, SWAPPING};

impl Install {
    /// Put the staged release in the installed copy's place. Renames only.
    pub fn swap(&self) -> Result<Swap, String> {
        self.staged().ok_or("no update is ready")?;
        let (root, staging) = (self.root(), self.staging());
        let (new, old) = (staging.join("new"), staging.join("old"));
        let failed = |error: std::io::Error| {
            format!(
                "the installed copy could not be replaced ({})",
                error.kind()
            )
        };
        let _ = std::fs::remove_dir_all(&old);
        std::fs::create_dir_all(&old).map_err(failed)?;
        let mut names: Vec<OsString> = std::fs::read_dir(&new)
            .map_err(failed)?
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .filter(|name| name != STAGING)
            .collect();
        names.sort();
        // Noted before the first rename, with the items to be moved, so a
        // swap cut short is put back at the next launch and not left part
        // old, part new.
        let swapping = staging.join(SWAPPING);
        let listed: Vec<_> = names.iter().map(|name| name.to_string_lossy()).collect();
        std::fs::write(&swapping, serde_json::json!(listed).to_string()).map_err(failed)?;
        let mut swap = Swap {
            root,
            new,
            old,
            moved: Vec::new(),
        };
        for name in names {
            if let Err(error) = swap.replace(&name) {
                swap.undo();
                let _ = std::fs::remove_file(&swapping);
                return Err(failed(error));
            }
        }
        let _ = std::fs::remove_file(&swapping);
        Ok(swap)
    }

    /// A swap was cut short (the window killed, the power lost) and left
    /// the installed copy part old, part new. Every item moved aside goes
    /// back to its place, and every new one that had arrived goes back to
    /// the staged copy. `false` when one could not be moved: nothing may
    /// be removed then.
    pub(super) fn put_back(&self) -> bool {
        let (root, staging) = (self.root(), self.staging());
        let (new, old) = (staging.join("new"), staging.join("old"));
        let noted: Vec<String> = std::fs::read_to_string(staging.join(SWAPPING))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        // Also what was moved aside under a name the note does not have.
        let aside = std::fs::read_dir(&old)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name());
        let there = |path: &PathBuf| path.symlink_metadata().is_ok();
        // Every noted item installed and none left staged: the swap had
        // finished and only its note was left (the process ended between
        // the last rename and the note's removal). The new copy is kept.
        if !noted.is_empty()
            && noted
                .iter()
                .all(|name| there(&root.join(name)) && !there(&new.join(name)))
        {
            reports::log::line("update: a replacement had finished; it is kept");
            let _ = std::fs::remove_file(staging.join(SWAPPING));
            return true;
        }
        let mut names: Vec<OsString> = noted.into_iter().map(OsString::from).chain(aside).collect();
        names.sort();
        names.dedup();
        let mut whole = true;
        for name in names {
            let installed = root.join(&name);
            let (staged, was) = (new.join(&name), old.join(&name));
            // The new item had arrived when the staged copy no longer
            // holds it.
            if there(&installed) && !there(&staged) {
                whole &= std::fs::rename(&installed, &staged).is_ok();
            }
            if there(&was) {
                whole &= std::fs::rename(&was, &installed).is_ok();
            }
        }
        reports::log::line(&format!(
            "update: a replacement that was cut short was {}",
            if whole { "undone" } else { "not undone" }
        ));
        if whole {
            let _ = std::fs::remove_file(staging.join(SWAPPING));
        }
        whole
    }
}

/// A replacement that has been made, and can still be undone.
#[derive(Debug)]
pub struct Swap {
    root: PathBuf,
    new: PathBuf,
    old: PathBuf,
    /// Each item replaced, and whether there was one before it.
    moved: Vec<(OsString, bool)>,
}

impl Swap {
    fn replace(&mut self, name: &OsString) -> std::io::Result<()> {
        let installed = self.root.join(name);
        let had = installed.symlink_metadata().is_ok();
        if had {
            std::fs::rename(&installed, self.old.join(name))?;
        }
        // Counted before the second rename, so a failure there is undone.
        self.moved.push((name.clone(), had));
        std::fs::rename(self.new.join(name), &installed)
    }

    /// Put the installed copy back as it was; the release stays staged.
    pub fn undo(self) {
        for (name, had) in self.moved.iter().rev() {
            let installed = self.root.join(name);
            if !self.new.join(name).exists() {
                let _ = std::fs::rename(&installed, self.new.join(name));
            }
            if *had {
                let _ = std::fs::rename(self.old.join(name), &installed);
            }
        }
    }
}
