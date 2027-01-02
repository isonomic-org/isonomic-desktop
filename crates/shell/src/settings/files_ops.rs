// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where files are saved: the folder the window's own save dialogs open
//! in, chosen on General. The person still picks each file's place there.
//! An app's save opens here too; the app is never told the folder.

use std::path::PathBuf;

use serde_json::Value;
use ui::{App, Context, Entity, PathPromptOptions};

use super::model::SettingsModel;
use super::pages::general::FILES_FOLDER;
use super::Settings;

/// Choosing the folder, as General shows it.
#[derive(Debug, Clone, Default)]
pub struct FilesOps {
    /// The folder chosen; `None` for the home folder.
    pub folder: Option<String>,
    /// The system's picker is open.
    pub picking: bool,
    /// The last folder choice did not reach disk and can be retried.
    pub retry: bool,
    /// Why the last choice could not be made or kept.
    pub failed: Option<String>,
}

/// The folder a save dialog opens in: the one chosen, or the home folder.
/// One that has gone since is left to the system, which opens the dialog
/// where it can.
pub(super) fn save_folder(model: &Entity<SettingsModel>, cx: &App) -> PathBuf {
    match model.read(cx).text(FILES_FOLDER, "") {
        "" => home_folder(),
        chosen => PathBuf::from(chosen),
    }
}

/// The person's home folder, where a save dialog opens when no other is
/// chosen.
pub(super) fn home_folder() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from)
}

impl Settings {
    /// What General shows: the folder kept, and how choosing it goes.
    pub(super) fn files_row(&self, cx: &App) -> FilesOps {
        let kept = self.model.read(cx).text(FILES_FOLDER, "");
        FilesOps {
            folder: (!kept.is_empty()).then(|| kept.to_owned()),
            retry: self.model.read(cx).failed_folder().is_some(),
            ..self.files.clone()
        }
    }

    /// Use the last choice again only while the same failure is current.
    /// The restored folder stays in use until the person clicks Retry.
    pub(super) fn retry_files_folder(&mut self, cx: &mut Context<Self>) {
        if self.files.picking {
            return;
        }
        self.model.update(cx, |model, cx| {
            if let Some(folder) = model.failed_folder().map(str::to_owned) {
                model.set(FILES_FOLDER, Value::String(folder), cx);
            }
        });
    }

    /// Ask for the folder in the system's picker and keep it.
    pub fn choose_files_folder(&mut self, cx: &mut Context<Self>) {
        if self.files.picking {
            return;
        }
        self.files.picking = true;
        self.files.failed = None;
        cx.notify();
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |view, cx| {
            let answer = asked.await;
            let _ = view.update(cx, |view, cx| {
                view.files.picking = false;
                match answer {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            view.keep_files_folder(path, cx);
                        }
                    }
                    Ok(Err(error)) => {
                        view.files.failed =
                            Some(format!("The folder picker couldn\u{2019}t open ({error})."));
                    }
                    // Cancelled, or the window went away.
                    Ok(Ok(None)) | Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn keep_files_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        // Settings are text: a name that is not would come back changed.
        let Some(kept) = path.to_str().map(str::to_owned) else {
            self.files.failed =
                Some("That folder\u{2019}s name can\u{2019}t be kept. Choose another.".into());
            return;
        };
        self.model.update(cx, |model, cx| {
            model.set(FILES_FOLDER, Value::String(kept), cx)
        });
    }
}
