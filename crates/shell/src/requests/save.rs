// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Saving a file an app made ([`WindowRequest::SaveFile`]): the system's
//! save dialog asks where, with the app's name for it filled in, and the
//! window writes it and says how that went. The app never learns where;
//! a cancelled save writes nothing.
//!
//! [`WindowRequest::SaveFile`]: isonomic_app::WindowRequest::SaveFile

mod write;

use std::path::Path;

use isonomic_app::SaveFile;
use ui::{AppContext as _, Context};

use crate::Shell;

/// The name the dialog suggests when the app gave none.
const UNTITLED: &str = "Untitled";

/// The file name in `name`, without any folder an app put before it: the
/// dialog suggests a name, never a place.
fn file_name(name: &str) -> &str {
    let last = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    match last {
        "" | "." | ".." => UNTITLED,
        last => last,
    }
}

/// What the window says once a save is done: where it went, or why not.
pub(crate) fn saved_words(path: &Path, written: std::io::Result<()>) -> String {
    match written {
        Ok(()) => format!("Saved to {}.", path.display()),
        Err(error) => format!("Could not save the file: {error}."),
    }
}

/// What the window says when the system's save dialog would not open.
pub(crate) fn no_dialog_words(error: impl std::fmt::Display) -> String {
    format!("Could not open the save dialog: {error}.")
}

impl Shell {
    /// Ask where to save `file` for the app `app`, write it there and
    /// show how that went under the app's name.
    pub(super) fn save_for_app(&mut self, app: &str, file: SaveFile, cx: &mut Context<Self>) {
        let title = self.app_name(app);
        let folder = self.save_folder(cx);
        let asked = cx.prompt_for_new_path(&folder, Some(file_name(&file.name)));
        cx.spawn(async move |shell, cx| {
            let said = match asked.await {
                Ok(Ok(Some(path))) => {
                    let data = file.data;
                    let at = path.clone();
                    let written = cx
                        .background_spawn(async move { write::export(&at, &data) })
                        .await;
                    Some(saved_words(&path, written))
                }
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(error)) => Some(no_dialog_words(error)),
            };
            if let Some(said) = said {
                let _ = shell.update(cx, |shell, cx| {
                    shell
                        .no_tabs()
                        .update(cx, |no_tabs, cx| no_tabs.add_notice(title, said, cx))
                });
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dialog_suggests_a_name_never_a_place() {
        assert_eq!(file_name("Poster.png"), "Poster.png");
        assert_eq!(file_name("../../etc/Poster.png"), "Poster.png");
        assert_eq!(file_name("C:\\Users\\x\\Poster.png"), "Poster.png");
        assert_eq!(file_name("folder/"), UNTITLED);
        assert_eq!(file_name(".."), UNTITLED);
        assert_eq!(file_name("  "), UNTITLED);
    }
}
