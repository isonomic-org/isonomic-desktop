// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `ISONOMIC_CANVAS`: a board shown in the Canvas tab at start.

use std::ffi::OsStr;
use std::path::Path;

use shell::canvas::Opened;
use ui::canvas::{blank_board, read_board, sample_board, MAX_DOCUMENT_BYTES};
use ui::AppContext as _;

/// Show the board `ISONOMIC_CANVAS` names in the Canvas tab: a board file,
/// `sample` for the bundled sample or `new` for an empty board. A file is
/// read and parsed off the foreground thread and saves back to itself; one
/// that does not exist yet starts empty and is made on the first save.
/// One that cannot be read is said in the tab.
pub fn from_env(window: ui::AnyWindowHandle, shell: ui::Entity<shell::Shell>, cx: &mut ui::App) {
    let Some(named) = std::env::var_os("ISONOMIC_CANVAS") else {
        return;
    };
    cx.spawn(async move |cx| {
        let (title, board) = cx.background_spawn(async move { read(&named) }).await;
        let _ = cx.update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_canvas(title, board, window, cx);
            })
        });
    })
    .detach();
}

/// The title and board of the canvas `named`.
fn read(named: &OsStr) -> (String, Result<Opened, String>) {
    let unsaved = |board| Opened {
        board,
        file: None,
        note: None,
    };
    if named == "sample" {
        return ("Sample".to_owned(), Ok(unsaved(sample_board())));
    }
    if named == "new" {
        return ("Untitled".to_owned(), Ok(unsaved(blank_board())));
    }
    let path = Path::new(named);
    let title = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Canvas".to_owned());
    let file = Some(path.to_path_buf());
    let board = match read_capped(path) {
        Ok(text) => read_board(&text).map(|(board, note)| Opened { board, file, note }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Opened {
            board: blank_board(),
            file,
            note: Some(format!(
                "{} is made when the canvas is saved.",
                path.display()
            )),
        }),
        Err(e) => Err(e.to_string()),
    }
    .map_err(|e| format!("Could not open {}: {e}", path.display()));
    (title, board)
}

/// The file's text, refused when it is longer than a board document may be.
fn read_capped(path: &Path) -> std::io::Result<String> {
    use std::io::Read as _;
    let limit = MAX_DOCUMENT_BYTES as u64;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(std::io::Error::other(format!(
            "it is longer than a board may be ({limit} bytes)"
        )));
    }
    String::from_utf8(bytes).map_err(|_| std::io::Error::other("it is not text (UTF-8)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_is_bundled_and_not_saved() {
        let (title, opened) = read(OsStr::new("sample"));
        assert_eq!(title, "Sample");
        let opened = opened.unwrap();
        assert!(opened.file.is_none());
        assert!(opened.board.shapes().count() > 5);
    }

    #[test]
    fn new_is_an_empty_page() {
        let (title, opened) = read(OsStr::new("new"));
        assert_eq!(title, "Untitled");
        let opened = opened.unwrap();
        assert_eq!(opened.board.pages().len(), 1);
        assert_eq!(opened.board.shapes().count(), 0);
    }

    #[test]
    fn a_file_is_read_with_its_name_as_the_title_and_saves_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Plans.board");
        std::fs::write(&path, ui::board::save(&sample_board())).unwrap();
        let (title, opened) = read(path.as_os_str());
        assert_eq!(title, "Plans");
        let opened = opened.unwrap();
        assert_eq!(opened.file.as_deref(), Some(path.as_path()));
        assert_eq!(
            opened.board.shapes().count(),
            sample_board().shapes().count()
        );
        assert!(opened.note.is_none());
    }

    #[test]
    fn a_missing_file_starts_empty_and_is_made_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fresh.board");
        let opened = read(path.as_os_str()).1.unwrap();
        assert_eq!(opened.file.as_deref(), Some(path.as_path()));
        assert_eq!(opened.board.shapes().count(), 0);
        assert!(opened
            .note
            .unwrap()
            .contains("made when the canvas is saved"));
    }

    #[test]
    fn a_file_that_is_not_a_board_is_said() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.board");
        std::fs::write(&path, "hello").unwrap();
        let (title, opened) = read(path.as_os_str());
        assert_eq!(title, "x");
        assert!(opened.unwrap_err().starts_with("Could not open"));
    }

    #[test]
    fn a_file_that_is_not_text_is_said() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.board");
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        let why = read(path.as_os_str()).1.unwrap_err();
        assert!(why.contains("not text"), "{why}");
    }
}
