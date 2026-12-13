// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `ISONOMIC_FLOW`: a node graph shown in the Flow developer tab at start.

use std::ffi::OsStr;
use std::path::Path;

use shell::flow::Opened;
use ui::flow_tab::{blank_flow, read_flow, sample_flow, MAX_DOCUMENT_BYTES};
use ui::AppContext as _;

/// Show the graph `ISONOMIC_FLOW` names in the Flow tab: a flow file,
/// `sample` for the bundled sample or `new` for an empty graph. A file is
/// read and parsed off the foreground thread; one that cannot be read is
/// said in the tab. Nothing is written back.
pub fn from_env(window: ui::AnyWindowHandle, shell: ui::Entity<shell::Shell>, cx: &mut ui::App) {
    let Some(named) = std::env::var_os("ISONOMIC_FLOW") else {
        return;
    };
    cx.spawn(async move |cx| {
        let (title, flow) = cx.background_spawn(async move { read(&named) }).await;
        let _ = cx.update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_flow(title, flow, window, cx);
            })
        });
    })
    .detach();
}

/// The title and graph of the flow `named`.
fn read(named: &OsStr) -> (String, Result<Opened, String>) {
    let unread = |document| Opened {
        document,
        note: None,
    };
    if named == "sample" {
        return ("Sample".to_owned(), Ok(unread(sample_flow())));
    }
    if named == "new" {
        return ("Untitled".to_owned(), Ok(unread(blank_flow())));
    }
    let path = Path::new(named);
    let title = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Flow".to_owned());
    let flow = read_capped(path)
        .map_err(|e| e.to_string())
        .and_then(|bytes| read_flow(&bytes))
        .map(|(document, note)| Opened { document, note })
        .map_err(|e| format!("Could not open {}: {e}", path.display()));
    (title, flow)
}

/// The file's bytes, refused when it is longer than a flow document may be.
fn read_capped(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read as _;
    let limit = MAX_DOCUMENT_BYTES as u64;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(std::io::Error::other(format!(
            "it is longer than a flow may be ({limit} bytes)"
        )));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_is_bundled() {
        let (title, flow) = read(OsStr::new("sample"));
        assert_eq!(title, "Sample");
        let opened = flow.unwrap();
        assert_eq!(opened.document.root().node_count(), 5);
        assert!(opened.note.is_none());
    }

    #[test]
    fn new_is_an_empty_graph() {
        let (title, flow) = read(OsStr::new("new"));
        assert_eq!(title, "Untitled");
        assert_eq!(flow.unwrap().document.root().node_count(), 0);
    }

    #[test]
    fn a_saved_file_is_read_with_its_name_as_the_title() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Totals.isoflow");
        let text = ui::flow_tab::engine().save(&sample_flow()).unwrap();
        std::fs::write(&path, text).unwrap();
        let (title, flow) = read(path.as_os_str());
        assert_eq!(title, "Totals");
        let opened = flow.unwrap();
        assert_eq!(opened.document.root().node_count(), 5);
        assert!(opened.note.is_none(), "{:?}", opened.note);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_said() {
        let (title, flow) = read(OsStr::new("/no/such/dir/x.isoflow"));
        assert_eq!(title, "x");
        assert!(flow
            .unwrap_err()
            .starts_with("Could not open /no/such/dir/x.isoflow"));
    }

    #[test]
    fn a_file_that_is_not_a_flow_is_said() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.isoflow");
        std::fs::write(&path, "{\"format\": \"other\"}").unwrap();
        let why = read(path.as_os_str()).1.unwrap_err();
        assert!(why.contains("not a document"), "{why}");
    }

    #[test]
    fn a_file_longer_than_a_flow_may_be_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.isoflow");
        std::fs::write(&path, vec![b' '; MAX_DOCUMENT_BYTES + 1]).unwrap();
        let why = read(path.as_os_str()).1.unwrap_err();
        assert!(why.contains("longer than a flow may be"), "{why}");
    }
}
