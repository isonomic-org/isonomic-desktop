// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The installed copy of Isonomic, and how a verified download takes its
//! place.
//!
//! | System | Installed as | Download | What is replaced |
//! | --- | --- | --- | --- |
//! | macOS | `Isonomic.app` | disk image | the app, whole |
//! | Linux | a folder with the window, the engine and `LICENSE` | `.tar.gz` | everything the new folder holds |
//! | Windows | a folder with the window and `LICENSE` | `.zip` | the same |
//!
//! A build run from a source tree is neither, and never updates itself.
//!
//! Two steps, so the click is quick and nothing is half replaced:
//!
//! 1. [`Install::stage`], in the background: unpack the download into
//!    `.isonomic-update/next` on the same disk as the installed copy, check
//!    it holds the window's program, and only then make it
//!    `.isonomic-update/new` and note which release it is. A release that
//!    fails its checks leaves the one staged before it as it was.
//! 2. [`Install::swap`], at the click: move each installed item aside into
//!    `.isonomic-update/old` and the new one into its place. Renames only;
//!    if one fails, those already done are undone ([`Swap::undo`]).
//!
//! The next launch removes what was left behind ([`Install::clean`]).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::json;

use crate::feed::{Release, Version};

mod swap;

pub use swap::Swap;

/// The working folder inside the install, and the start of its name
/// beside the app on macOS ([`Install::staging`]).
pub const STAGING: &str = ".isonomic-update";
const MARKER: &str = "ready.json";
/// How it is said that the install folder cannot be written.
pub(crate) const UNWRITABLE: &str = "the folder Isonomic is installed in cannot be written";
/// There while a swap is under way, naming the items it moves: one that
/// was cut short is put back at the next launch ([`Install::clean`]).
const SWAPPING: &str = "swapping";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Linux,
    Windows,
}

impl Os {
    /// The system this window was built for, if it is one that updates.
    pub fn this() -> Option<Self> {
        match std::env::consts::OS {
            "macos" => Some(Self::Mac),
            "linux" => Some(Self::Linux),
            "windows" => Some(Self::Windows),
            _ => None,
        }
    }
}

/// The installed copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub os: Os,
    /// The app bundle on macOS, the folder elsewhere.
    pub target: PathBuf,
    /// The window's program, by its file name.
    program: OsString,
    /// Where the Mac's disk-image tools are; the system's own unless a
    /// test stands in for them.
    tools: PathBuf,
}

/// A folder in the path of an app the system runs from a read-only place
/// of its own, because it was opened where it was downloaded and never
/// moved: not an installed copy.
const MOVED_ASIDE: &str = "AppTranslocation";

/// Where macOS keeps `hdiutil`, `ditto` and `codesign`.
const MAC_TOOLS: &str = "/usr/bin";

/// Why a download was not staged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageError {
    /// The download is not a release this copy can take: it could not be
    /// unpacked, does not hold the window's program, or its signature is
    /// not valid. The same file would fail the same way.
    Refused(String),
    /// This machine could not keep it: the folder cannot be written or
    /// the disk is full. Nothing is wrong with the download.
    Disk(String),
}

impl std::fmt::Display for StageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(why) | Self::Disk(why) => f.write_str(why),
        }
    }
}

impl From<StageError> for String {
    fn from(error: StageError) -> Self {
        error.to_string()
    }
}

/// The folder the copy is in cannot be written.
fn unwritable(error: std::io::Error) -> StageError {
    StageError::Disk(format!("{UNWRITABLE} ({})", error.kind()))
}

/// What was unpacked could not be kept.
fn not_kept(error: std::io::Error) -> StageError {
    StageError::Disk(format!("the update could not be kept ({})", error.kind()))
}

/// The release staged in `.isonomic-update/new`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub version: String,
    pub build: String,
    pub sha256: String,
}

impl Install {
    /// The installed copy the program at `exe` runs from, or `None` when
    /// it is not installed in a shape a release has.
    pub fn find(os: Os, exe: &Path) -> Option<Self> {
        let program = exe.file_name()?.to_os_string();
        let folder = exe.parent()?;
        let target = match os {
            Os::Mac => {
                let contents = folder.parent()?;
                let app = contents.parent()?;
                // An app opened from its disk image, or anywhere else on a
                // mounted volume, is not installed.
                let bundle = folder.ends_with("Contents/MacOS")
                    && app.extension().is_some_and(|e| e == "app")
                    && !app.starts_with("/Volumes")
                    && !app.components().any(|part| part.as_os_str() == MOVED_ASIDE);
                bundle.then(|| app.to_path_buf())?
            }
            // A release folder carries the licence beside the programs; a
            // build folder does not.
            Os::Linux | Os::Windows => folder
                .join("LICENSE")
                .is_file()
                .then(|| folder.to_path_buf())?,
        };
        Some(Self {
            os,
            target,
            program,
            tools: MAC_TOOLS.into(),
        })
    }

    /// The copy at `target`, whose window program is called `program`.
    pub fn at(os: Os, target: &Path, program: &std::ffi::OsStr) -> Self {
        Self {
            os,
            target: target.to_path_buf(),
            program: program.to_os_string(),
            tools: MAC_TOOLS.into(),
        }
    }

    /// The same copy, with the Mac's disk-image tools taken from `folder`:
    /// for a test of the disk-image steps on a system without them.
    pub fn with_tools(mut self, folder: &Path) -> Self {
        self.tools = folder.to_path_buf();
        self
    }

    /// Whether a release could be staged and swapped in here at all: the
    /// staging folder can be made and written, and so can each folder the
    /// swap moves (a folder moved to another parent is changed itself).
    /// Tried before a download, so a copy this account cannot change is
    /// not fetched for nothing.
    pub fn can_stage(&self) -> Result<(), String> {
        let staging = self.staging();
        let tried = std::fs::create_dir_all(&staging)
            .and_then(|()| probe(&staging))
            .and_then(|()| {
                self.moved_folders()
                    .iter()
                    .try_for_each(|folder| probe(folder))
            });
        // Left as it was found: gone again if nothing else is in it.
        let _ = std::fs::remove_dir(&staging);
        tried.map_err(|error| format!("{UNWRITABLE} ({})", error.kind()))
    }

    /// The folders a swap moves into the working folder: the app on
    /// macOS, each folder of the installed copy elsewhere.
    fn moved_folders(&self) -> Vec<PathBuf> {
        match self.os {
            Os::Mac => vec![self.target.clone()],
            Os::Linux | Os::Windows => std::fs::read_dir(&self.target)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .filter(|entry| entry.file_name() != STAGING)
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .map(|entry| entry.path())
                .collect(),
        }
    }

    /// The folder whose items are replaced.
    pub(crate) fn root(&self) -> PathBuf {
        match self.os {
            Os::Mac => self.target.parent().unwrap_or(&self.target).to_path_buf(),
            Os::Linux | Os::Windows => self.target.clone(),
        }
    }

    /// The working folder. Beside the app on macOS it carries the app's
    /// name, so two copies in one folder never share it.
    pub fn staging(&self) -> PathBuf {
        match self.os {
            Os::Mac => {
                let app = self.target.file_stem().unwrap_or_default();
                let mut name = OsString::from(format!("{STAGING}-"));
                name.push(app);
                self.root().join(name)
            }
            Os::Linux | Os::Windows => self.root().join(STAGING),
        }
    }

    /// What is started to open the installed copy: the app on macOS, the
    /// window's program elsewhere.
    pub fn launch_path(&self) -> PathBuf {
        match self.os {
            Os::Mac => self.target.clone(),
            Os::Linux | Os::Windows => self.target.join(&self.program),
        }
    }

    /// The window's program inside an unpacked copy at `new`.
    fn program_in(&self, new: &Path) -> PathBuf {
        match self.os {
            Os::Mac => new
                .join(self.target.file_name().unwrap_or_default())
                .join("Contents/MacOS")
                .join(&self.program),
            Os::Linux | Os::Windows => new.join(&self.program),
        }
    }

    /// The release that is staged and whole, if any.
    pub fn staged(&self) -> Option<Staged> {
        let staging = self.staging();
        let text = std::fs::read_to_string(staging.join(MARKER)).ok()?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        let field = |key: &str| value[key].as_str().map(str::to_string);
        let new = staging.join("new");
        (real_folder(&new) && self.program_in(&new).is_file()).then_some(())?;
        Some(Staged {
            version: field("version")?,
            build: field("build")?,
            sha256: field("sha256")?,
        })
    }

    /// At launch: remove what the last update left behind, and a staged
    /// release that is not later than `current`.
    pub fn clean(&self, current: &Version) {
        let staging = self.staging();
        if !staging.is_dir() {
            return;
        }
        // A swap cut short is put back before anything is removed; one
        // that could not be is left as it is, old items and all.
        if staging.join(SWAPPING).exists() && !self.put_back() {
            return;
        }
        for left in ["old", "next", "unpack", "mount"] {
            let _ = std::fs::remove_dir_all(staging.join(left));
        }
        let later = self
            .staged()
            .and_then(|staged| Version::parse(&staged.version, &staged.build))
            .is_some_and(|staged| staged > *current);
        if !later {
            let _ = std::fs::remove_dir_all(&staging);
        }
    }

    /// Unpack the verified download at `archive` into the staging folder
    /// and check it. Runs the system's own tools and waits for them: call
    /// it off the foreground thread.
    pub fn stage(&self, archive: &Path, release: &Release) -> Result<(), StageError> {
        let staging = self.staging();
        // Unpacked beside what is staged, which is replaced only once the
        // new copy has passed its checks: a release that fails here
        // leaves one staged earlier on offer.
        let (next, unpack) = (staging.join("next"), staging.join("unpack"));
        for stale in [&next, &unpack] {
            let _ = std::fs::remove_dir_all(stale);
        }
        std::fs::create_dir_all(&unpack).map_err(unwritable)?;
        let unpacked = match self.os {
            Os::Mac => self.copy_from_image(archive, &staging, &next),
            Os::Linux | Os::Windows => self.unpack_archive(archive, &unpack, &next),
        };
        let _ = std::fs::remove_dir_all(&unpack);
        let checked = unpacked.and_then(|()| match self.program_in(&next).is_file() {
            true => Ok(()),
            false => Err(StageError::Refused(
                "the download does not hold Isonomic".into(),
            )),
        });
        if let Err(why) = checked {
            let _ = std::fs::remove_dir_all(&next);
            return Err(why);
        }
        self.discard_staged();
        std::fs::rename(&next, staging.join("new")).map_err(not_kept)?;
        let marker = json!({
            "version": release.version,
            "build": release.build,
            "sha256": release.sha256,
        });
        std::fs::write(staging.join(MARKER), marker.to_string()).map_err(not_kept)
    }

    /// Stop offering the staged release: its marker and its copy go.
    pub fn discard_staged(&self) {
        let staging = self.staging();
        let _ = std::fs::remove_file(staging.join(MARKER));
        let _ = std::fs::remove_dir_all(staging.join("new"));
    }

    /// A `.tar.gz` or `.zip` holding one folder: that folder becomes `new`.
    fn unpack_archive(&self, archive: &Path, unpack: &Path, new: &Path) -> Result<(), StageError> {
        let tool = match self.os {
            // The system's own, which reads both archive kinds; one found
            // on the path first may read only one.
            Os::Windows => std::env::var_os("SystemRoot")
                .map(|root| PathBuf::from(root).join("System32").join("tar.exe"))
                .unwrap_or_else(|| "tar.exe".into()),
            _ => "tar".into(),
        };
        run(Command::new(tool)
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(unpack))
        .map_err(|failed| failed.while_writing(unpack))?;
        let mut items = std::fs::read_dir(unpack)
            .map_err(|_| StageError::Refused("the download could not be unpacked".into()))?
            .filter_map(Result::ok)
            .map(|entry| entry.path());
        match (items.next(), items.next()) {
            // A real folder: a link would lead the swap out of here.
            (Some(folder), None) if real_folder(&folder) => {
                std::fs::rename(folder, new).map_err(not_kept)
            }
            _ => Err(StageError::Refused(
                "the download does not hold Isonomic".into(),
            )),
        }
    }

    /// A disk image holding the app: the app is copied to `new`, under the
    /// installed app's own name, and its seal is checked.
    fn copy_from_image(&self, image: &Path, staging: &Path, new: &Path) -> Result<(), StageError> {
        let mount = staging.join("mount");
        std::fs::create_dir_all(&mount)
            .and_then(|()| std::fs::create_dir_all(new))
            .map_err(not_kept)?;
        let attach = [
            "attach",
            "-nobrowse",
            "-readonly",
            "-noautoopen",
            "-mountpoint",
        ];
        let tool = |name: &str| Command::new(self.tools.join(name));
        run(tool("hdiutil").args(attach).arg(&mount).arg(image))
            .map_err(|failed| failed.while_writing(staging))?;
        let copied = (|| {
            let app = std::fs::read_dir(&mount)
                .ok()
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .find(|path| path.extension().is_some_and(|e| e == "app") && path.is_dir())
                .ok_or_else(|| StageError::Refused("the download does not hold Isonomic".into()))?;
            let copy = new.join(self.target.file_name().unwrap_or_default());
            run(tool("ditto").arg(app).arg(&copy)).map_err(|failed| failed.while_writing(new))?;
            // The app's signature seals every file in it.
            let verify = ["--verify", "--deep", "--strict"];
            run(tool("codesign").args(verify).arg(&copy))
                .map_err(|_| StageError::Refused("the new app's signature is not valid".into()))
        })();
        let _ = run(tool("hdiutil").args(["detach", "-force"]).arg(&mount));
        let _ = std::fs::remove_dir(&mount);
        copied
    }
}

/// Make and remove a file in `folder`: whether it can be written.
fn probe(folder: &Path) -> std::io::Result<()> {
    let probe = folder.join(format!("{STAGING}-probe"));
    std::fs::write(&probe, "").and_then(|()| std::fs::remove_file(&probe))
}

/// Whether `path` is a folder itself, not a link to one.
fn real_folder(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|found| found.is_dir())
}

/// What a failed tool says when the disk, not the download, was the
/// trouble. The tools are run in the plain locale, so in these words.
/// "Permission denied" is not among them: an archive can cause it (a
/// read-only folder with files inside), and a folder that really cannot
/// be written is found by the write probe.
const DISK_TROUBLE: [&str; 3] = [
    "No space left on device",
    "Disk quota exceeded",
    "Read-only file system",
];

/// A tool that did not run to a good end.
#[derive(Debug)]
struct Failed {
    /// What it said was about the disk it wrote to.
    disk: bool,
}

impl Failed {
    /// Why staging stopped, for a tool that was writing into `folder`: a
    /// disk that is full or a folder that cannot be written is this
    /// machine's trouble; anything else is the download's.
    fn while_writing(self, folder: &Path) -> StageError {
        if self.disk || probe(folder).is_err() {
            StageError::Disk(
                "the update could not be kept (the disk is full or cannot be written)".into(),
            )
        } else {
            StageError::Refused("the download could not be unpacked".into())
        }
    }
}

/// Run a tool to its end. What it printed goes to the window's log, not
/// to the person.
fn run(command: &mut Command) -> Result<(), Failed> {
    let tool = Path::new(command.get_program())
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let output = command.env("LC_ALL", "C").stdin(Stdio::null()).output();
    match output {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => {
            let said = String::from_utf8_lossy(&output.stderr);
            let disk = DISK_TROUBLE.iter().any(|words| said.contains(words));
            let said = said.lines().next().unwrap_or("");
            reports::log::line(&format!(
                "update: {tool} failed ({}): {said}",
                output.status
            ));
            Err(Failed { disk })
        }
        Err(error) => {
            reports::log::line(&format!("update: {tool} did not start: {}", error.kind()));
            Err(Failed { disk: false })
        }
    }
}
