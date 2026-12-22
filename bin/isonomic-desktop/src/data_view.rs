// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `ISONOMIC_DATA_VIEW`: a table of data shown in the Data tab at start.

use std::ffi::OsStr;
use std::path::Path;

use ui::data_table::{delimiter_for, read_delimited_editable, Editable, MAX_TEXT_BYTES};
use ui::AppContext as _;

/// Show the table `ISONOMIC_DATA_VIEW` names in the Data tab: a file of
/// comma- or tab-separated text with a header line, or `sample` for the
/// bundled one. The file is read and parsed off the foreground thread; one
/// that cannot be read is said in the tab. With developer tabs on and
/// nothing named, the sample. Edits to it are kept in the
/// engine, not written back to the file.
pub fn from_env(
    window: ui::AnyWindowHandle,
    shell: ui::Entity<shell::Shell>,
    developer: bool,
    cx: &mut ui::App,
) {
    let named = std::env::var_os("ISONOMIC_DATA_VIEW");
    let Some(named) = named.or_else(|| developer.then(|| "sample".into())) else {
        return;
    };
    cx.spawn(async move |cx| {
        let (title, table) = cx.background_spawn(async move { read_table(&named) }).await;
        let _ = cx.update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_editable_data(title, table, window, cx);
            })
        });
    })
    .detach();
}

/// The title and table of the data at `named`.
fn read_table(named: &OsStr) -> (String, Result<Editable, String>) {
    if named == "sample" {
        return (
            "Sample".to_owned(),
            read_delimited_editable(shell::data::SAMPLE, ','),
        );
    }
    let path = Path::new(named);
    let title = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Data".to_owned());
    let table = read_capped(path)
        .map_err(|e| e.to_string())
        .and_then(|text| read_delimited_editable(&text, delimiter_for(path)))
        .map_err(|e| format!("Could not read {}: {e}", path.display()));
    (title, table)
}

/// The file's text, refused when it is longer than a table may be.
fn read_capped(path: &Path) -> std::io::Result<String> {
    use std::io::Read as _;
    let limit = MAX_TEXT_BYTES as u64;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(std::io::Error::other(format!(
            "it is longer than a table may be ({limit} bytes)"
        )));
    }
    String::from_utf8(bytes).map_err(|_| std::io::Error::other("it is not text (UTF-8)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_is_bundled() {
        let (title, table) = read_table(OsStr::new("sample"));
        assert_eq!(title, "Sample");
        let table = table.unwrap();
        let table = table.table();
        assert_eq!(table.len(), 12);
        assert!(table.specs().iter().all(|spec| spec.editable));
    }

    #[test]
    fn a_file_is_read_with_its_name_as_the_title() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Team scores.csv");
        std::fs::write(&path, "Name,Score\nAda,9\nGrace,7\n").unwrap();
        let (title, table) = read_table(path.as_os_str());
        assert_eq!(title, "Team scores");
        let table = table.unwrap();
        let table = table.table();
        assert_eq!(table.len(), 2);
        assert_eq!(table.specs()[0].title, "Name");
    }

    #[test]
    fn a_tab_separated_file_is_split_on_tabs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.tsv");
        std::fs::write(&path, "a\tb\n1\t2\n").unwrap();
        let table = read_table(path.as_os_str()).1.unwrap();
        assert_eq!(table.table().specs().len(), 2);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_said() {
        let (title, table) = read_table(OsStr::new("/no/such/dir/x.csv"));
        assert_eq!(title, "x");
        assert!(table
            .unwrap_err()
            .starts_with("Could not read /no/such/dir/x.csv"));
    }

    #[test]
    fn a_file_that_is_not_text_is_said() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.csv");
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        let why = read_table(path.as_os_str()).1.unwrap_err();
        assert!(why.contains("not text"), "{why}");
    }

    #[test]
    fn a_file_longer_than_a_table_may_be_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.csv");
        // Cut by the limit in the middle of a character: still too long.
        let text = "é".repeat(MAX_TEXT_BYTES / 2 + 1);
        std::fs::write(&path, text).unwrap();
        let why = read_table(path.as_os_str()).1.unwrap_err();
        assert!(why.contains("longer than a table may be"), "{why}");
    }
}
