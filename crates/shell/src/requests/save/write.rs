// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A failed export must leave the chosen file intact. Write and sync a
//! private sibling before putting it in place, even on a full disk.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use tempfile::NamedTempFile;

pub(super) fn export(path: &Path, bytes: &[u8]) -> io::Result<()> {
    save(path, |file| file.write_all(bytes))
}

/// A directory may be writable while a file in it is not. Check the
/// destination itself without truncating it. Do not replace a link, pipe
/// or directory with a regular file.
fn existing(path: &Path) -> io::Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
        Ok(info) if !info.is_file() => Err(ErrorKind::InvalidInput.into()),
        Ok(info) if info.permissions().readonly() => Err(ErrorKind::PermissionDenied.into()),
        Ok(info) => {
            OpenOptions::new().write(true).open(path)?;
            Ok(Some(info))
        }
    }
}

fn unchanged(before: &Metadata, after: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if before.dev() != after.dev() || before.ino() != after.ino() {
            return false;
        }
    }
    before.len() == after.len() && before.modified().ok() == after.modified().ok()
}

fn save(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let folder = path.parent().ok_or(ErrorKind::InvalidInput)?;
    let original = existing(path)?;
    let mut next = NamedTempFile::new_in(folder)?;
    write(next.as_file_mut())?;
    next.as_file().sync_all()?;
    let result = match original {
        None => next.persist_noclobber(path),
        Some(before) => {
            if !existing(path)?.is_some_and(|after| unchanged(&before, &after)) {
                return Err(io::Error::other("The destination changed while saving"));
            }
            next.persist(path)
        }
    };
    result.map(|_| ()).map_err(|e| e.error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_write_neither_overwrites_nor_leaves_a_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("page.html");
        for existed in [false, true] {
            if existed {
                fs::write(&path, "original").unwrap();
            }
            let result = save(&path, |out| {
                out.write_all(b"partial")?;
                Err(ErrorKind::WriteZero.into())
            });
            assert_eq!(result.unwrap_err().kind(), ErrorKind::WriteZero);
            assert_eq!(dir.path().read_dir().unwrap().count(), usize::from(existed));
            if existed {
                assert_eq!(fs::read(&path).unwrap(), b"original");
            }
        }
    }

    #[test]
    fn an_export_does_not_replace_a_file_that_appeared_or_changed_during_the_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("page.png");
        for existed in [false, true] {
            if existed {
                fs::write(&path, "original").unwrap();
            }
            assert!(save(&path, |out| {
                out.write_all(b"new")?;
                fs::write(&path, "someone else's change")
            })
            .is_err());
            assert_eq!(fs::read(&path).unwrap(), b"someone else's change");
            assert_eq!(dir.path().read_dir().unwrap().count(), 1);
        }
    }

    #[test]
    fn successful_exports_create_and_replace_only_the_chosen_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("whole.zip");
        for data in [b"first".as_slice(), b"second", b""] {
            export(&path, data).unwrap();
            assert_eq!(fs::read(&path).unwrap(), data);
            assert_eq!(dir.path().read_dir().unwrap().count(), 1);
        }
    }

    #[cfg(unix)]
    #[test]
    fn links_and_protected_files_are_untouched() {
        use std::os::unix::fs::{symlink, PermissionsExt as _};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("page.html");
        let link = dir.path().join("link.html");
        fs::write(&path, "original").unwrap();
        symlink(&path, &link).unwrap();
        assert!(export(&link, b"new").is_err());
        assert_eq!(fs::read_link(&link).unwrap(), path);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        assert_eq!(
            export(&path, b"new").unwrap_err().kind(),
            ErrorKind::PermissionDenied
        );
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    }
}
