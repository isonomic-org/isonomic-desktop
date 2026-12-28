// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Opening files for an app ([`WindowRequest::OpenFiles`]): the system's
//! open dialog lets the person pick, the window reads what they chose and
//! hands it to the app's `files_opened` with the ask's tag, an empty list
//! when they cancel. The app never learns the paths. A file over
//! [`MAX_OPENED_FILE`], one the window cannot read and one of a type the
//! app did not ask for are left out.
//!
//! [`WindowRequest::OpenFiles`]: isonomic_app::WindowRequest::OpenFiles

use std::path::{Path, PathBuf};

use isonomic_app::{OpenFiles, OpenedFile, MAX_OPENED_FILE};
use ui::{AppContext as _, Context, PathPromptOptions};

use super::WindowAsk;
use crate::Shell;

/// Media types by extension, for the files the window hands apps. Any
/// other is `application/octet-stream`.
const MEDIA_TYPES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
    ("bmp", "image/bmp"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("ico", "image/x-icon"),
    ("heic", "image/heic"),
    ("pdf", "application/pdf"),
    ("json", "application/json"),
    ("zip", "application/zip"),
    ("txt", "text/plain"),
    ("md", "text/markdown"),
    ("csv", "text/csv"),
    ("tsv", "text/tab-separated-values"),
    ("html", "text/html"),
    ("htm", "text/html"),
    ("xml", "application/xml"),
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("wav", "audio/wav"),
    ("ogg", "audio/ogg"),
    ("flac", "audio/flac"),
    ("mp4", "video/mp4"),
    ("mov", "video/quicktime"),
    ("webm", "video/webm"),
];

/// What any other file is.
const ANY: &str = "application/octet-stream";

/// The media type of the file called `name`, by its extension.
pub(super) fn media_type(name: &str) -> &'static str {
    let Some((_, extension)) = name.rsplit_once('.') else {
        return ANY;
    };
    MEDIA_TYPES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(extension))
        .map_or(ANY, |(_, media)| media)
}

/// Whether a file called `name`, of `media`, is of one of `types`: an
/// extension (`.svg`), a media type (`image/png`) or a family
/// (`image/*`). Any file when `types` is empty.
pub(super) fn wanted(types: &[String], name: &str, media: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, e)| e);
    types.is_empty()
        || types.iter().any(|kind| match kind.strip_prefix('.') {
            Some(asked) => extension.is_some_and(|e| e.eq_ignore_ascii_case(asked)),
            None => match kind.strip_suffix("/*") {
                Some(family) => media.split('/').next() == Some(family),
                None => kind.eq_ignore_ascii_case(media),
            },
        })
}

/// Read the file at `path` as the app is handed it; `None` for one that
/// is too big, cannot be read, or is not of `types`.
fn read(path: &Path, types: &[String]) -> Option<OpenedFile> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let content_type = media_type(&name);
    if !wanted(types, &name, content_type) {
        return None;
    }
    let size = std::fs::metadata(path).ok().filter(|m| m.is_file())?.len();
    if size > MAX_OPENED_FILE as u64 {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    (data.len() <= MAX_OPENED_FILE).then(|| OpenedFile {
        name,
        content_type: content_type.to_string(),
        data,
    })
}

/// The files the person picked at `paths`, read for the ask `ask`: at
/// most one unless it asked for more.
pub(super) fn read_picked(paths: &[PathBuf], ask: &OpenFiles) -> Vec<OpenedFile> {
    let read = paths.iter().filter_map(|path| read(path, &ask.types));
    let most = if ask.multiple { usize::MAX } else { 1 };
    read.take(most).collect()
}

impl Shell {
    /// Show the open dialog for the app `app`'s ask, read what the person
    /// picks, and hand it to the app at the next draw.
    pub(super) fn open_files_for_app(
        &mut self,
        app: String,
        ask: OpenFiles,
        cx: &mut Context<Self>,
    ) {
        if self.openable(&app).is_none() {
            return;
        }
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: ask.multiple,
            prompt: None,
        });
        cx.spawn(async move |shell, cx| {
            let paths = match asked.await {
                Ok(Ok(Some(paths))) => paths,
                // Cancelled, or the dialog would not open: nothing picked.
                _ => Vec::new(),
            };
            let files = cx
                .background_spawn({
                    let ask = ask.clone();
                    async move { read_picked(&paths, &ask) }
                })
                .await;
            let tag = ask.tag;
            let _ = shell.update(cx, |shell, cx| {
                shell.ask_window(WindowAsk::Files { app, tag, files }, cx)
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(kinds: &[&str]) -> Vec<String> {
        kinds.iter().map(|k| k.to_string()).collect()
    }

    #[test]
    fn a_files_type_follows_its_extension() {
        assert_eq!(media_type("Poster.PNG"), "image/png");
        assert_eq!(media_type("logo.svg"), "image/svg+xml");
        assert_eq!(media_type("notes"), ANY);
        assert_eq!(media_type("archive.xyz"), ANY);
    }

    #[test]
    fn only_the_types_an_app_reads_are_handed_to_it() {
        assert!(wanted(&[], "anything.bin", ANY));
        let images = types(&["image/png", ".svg"]);
        assert!(wanted(&images, "a.png", "image/png"));
        assert!(wanted(&images, "b.SVG", "image/svg+xml"));
        assert!(!wanted(&images, "c.jpg", "image/jpeg"));
        let family = types(&["image/*"]);
        assert!(wanted(&family, "c.jpg", "image/jpeg"));
        assert!(!wanted(&family, "d.pdf", "application/pdf"));
    }
}
