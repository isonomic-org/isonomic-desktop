// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Capsule & storage's reads and actions. What the system knows (the
//! disk's size and free space, whether the disk is encrypted) is read by
//! the window, off the foreground thread; models' sizes come from the
//! engine's catalogue. Deleting all data is the engine's to do: the window
//! never deletes Capsule files itself, and asks only an engine that can.

use std::path::{Path, PathBuf};

use ui::{AppContext as _, Context};

use super::data::Loaded;
use super::pages::storage::UNUSED_MODELS_PAGE;
use super::Settings;

/// The disk the Capsule is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Disk {
    pub total: u64,
    pub free: u64,
}

/// What Capsule & storage shows besides the models.
#[derive(Debug, Clone, Default)]
pub struct StorageData {
    /// The Capsule folder, as the window was given it.
    pub capsule: Option<PathBuf>,
    /// Read once each time the page is shown.
    pub asked: bool,
    pub disk: Loaded<Disk>,
    /// Whether the system encrypts the disk; `None` where it can't say.
    pub encrypted: Loaded<Option<bool>>,
    /// Delete all data was confirmed and not yet answered.
    pub deleting: bool,
    pub delete_failed: Option<String>,
    /// The engine said everything was deleted.
    pub deleted: bool,
}

/// The disk holding `path`.
#[cfg(unix)]
pub fn disk_of(path: &Path) -> Result<Disk, String> {
    let stat = rustix::fs::statvfs(path).map_err(|error| error.to_string())?;
    Ok(Disk {
        total: stat.f_blocks.saturating_mul(stat.f_frsize),
        free: stat.f_bavail.saturating_mul(stat.f_frsize),
    })
}

#[cfg(windows)]
pub fn disk_of(path: &Path) -> Result<Disk, String> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: `wide` ends in a NUL and outlives the call; the two answers
    // go to live `u64`s, and the third, not wanted, is null as allowed.
    let read =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    if read == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(Disk { total, free })
}

#[cfg(not(any(unix, windows)))]
pub fn disk_of(_: &Path) -> Result<Disk, String> {
    Err("This system doesn\u{2019}t say yet.".into())
}

/// Whether the system encrypts the disk, from its own tool's answer.
pub fn encrypted_from(answer: &str) -> Option<bool> {
    let answer = answer.to_lowercase();
    if answer.contains("is on") {
        Some(true)
    } else if answer.contains("is off") {
        Some(false)
    } else {
        None
    }
}

/// Ask the system whether the disk is encrypted. Only the Mac is asked.
fn ask_encrypted() -> Option<bool> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let out = std::process::Command::new("/usr/bin/fdesetup")
        .arg("status")
        .output()
        .ok()?;
    encrypted_from(&String::from_utf8_lossy(&out.stdout))
}

impl Settings {
    /// Tell Settings where the Capsule is.
    pub fn set_capsule(&mut self, capsule: PathBuf, cx: &mut Context<Self>) {
        self.storage.capsule = Some(capsule);
        cx.notify();
    }

    /// Read the disk and its encryption, once each time the page is shown.
    pub fn load_storage(&mut self, cx: &mut Context<Self>) {
        self.storage.asked = true;
        self.storage.disk = Loaded::Waiting;
        self.storage.encrypted = Loaded::Waiting;
        let place = self
            .storage
            .capsule
            .clone()
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
        let read = cx.background_spawn(async move {
            let disk = match place {
                Some(place) => disk_of(&place),
                None => Err("The Capsule folder isn\u{2019}t known.".into()),
            };
            (disk, ask_encrypted())
        });
        cx.spawn(async move |view, cx| {
            let (disk, encrypted) = read.await;
            let _ = view.update(cx, |view, cx| {
                view.storage.disk = Loaded::from(disk);
                view.storage.encrypted = Loaded::Ready(encrypted);
                cx.notify();
            });
        })
        .detach();
    }

    /// Show the Capsule folder in the system's file browser.
    pub fn show_capsule(&self, cx: &mut Context<Self>) {
        if let Some(capsule) = &self.storage.capsule {
            cx.reveal_path(capsule);
        }
    }

    /// Open Clean up's list of installed models.
    pub fn open_unused_models(&mut self, cx: &mut Context<Self>) {
        self.selection.update(cx, |selection, cx| {
            selection.open_sub_page(UNUSED_MODELS_PAGE, cx)
        });
    }

    /// Whether the engine can delete everything in the Capsule.
    pub fn can_delete_all_data(&self) -> bool {
        self.connected
            && self
                .engine
                .as_ref()
                .is_some_and(|engine| engine.can_delete_all_data())
    }

    /// Ask the engine to delete everything Isonomic keeps on this
    /// computer: only after the typed confirmation.
    pub fn delete_all_data(&mut self, cx: &mut Context<Self>) {
        if self.storage.deleting || !self.can_delete_all_data() {
            return;
        }
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.storage.deleting = true;
        self.storage.delete_failed = None;
        self.storage.deleted = false;
        cx.notify();
        let delete = engine.delete_all_data();
        cx.spawn(async move |view, cx| {
            let answer = delete.await;
            let _ = view.update(cx, |view, cx| {
                view.storage.deleting = false;
                view.storage.deleted = answer.is_ok();
                view.storage.delete_failed = answer.err();
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_s_answer_reads_on_off_or_unknown() {
        assert_eq!(encrypted_from("Encryption is On.\n"), Some(true));
        assert_eq!(encrypted_from("Encryption is Off."), Some(false));
        assert_eq!(encrypted_from(""), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_disk_of_a_real_folder_has_a_size() {
        let disk = disk_of(Path::new("/")).unwrap();
        assert!(disk.total > 0 && disk.free <= disk.total);
        assert!(disk_of(Path::new("/no/such/folder/here")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn the_disk_of_a_real_folder_has_a_size() {
        let disk = disk_of(&std::env::temp_dir()).unwrap();
        assert!(disk.total > 0 && disk.free <= disk.total);
        assert!(disk_of(Path::new(r"Q:\no\such\folder")).is_err());
    }
}
