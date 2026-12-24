// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `cargo xtask release`: the release folder, handed to whoever publishes
//! the download.
//!
//! ```text
//! dist/release/
//!   Isonomic-<version>-<build>.dmg          the app, an Applications link and the first-open note
//!   Isonomic-<version>-<build>.dmg.sha256   `shasum -a 256` format
//!   Isonomic-<version>-<build>.json         version, build, file, size, hash, minimum macOS, architectures
//!   Opening Isonomic the first time.md      the same note, beside the download
//! ```
//!
//! A notarized release has no first-open note: macOS opens it like any
//! other app, and the note says it is not signed.
//!
//! The app is universal and ad-hoc signed (`bundle`). Without `--sign`,
//! Developer ID signing, notarization and stapling run as a dry run:
//! skipped with no certificate, printed with one. With `--sign` they run
//! for real (`developer_id`), before the image is hashed. Nothing here
//! links to or knows about a website.
//!
//! With `--test-version` the same is made of Isonomic Test, in
//! `dist/test-version/` (`edition`).

use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};
use updates::{ENV_KEY, ENV_URL};

use crate::bundle::{self, MINIMUM_MACOS};
use crate::edition::Edition;
use crate::{developer_id, release, util};

/// The name the note beside the download has.
pub const FIRST_OPEN_NAME: &str = "Opening Isonomic the first time.md";

/// The steps of a release that touch the Mac's tools. `assemble` decides
/// their order, and the tests check that order against stand-ins.
pub trait Steps {
    /// The Developer ID to sign with, or why there is none.
    fn identity(&mut self) -> Result<String, String>;
    /// Build the app; `sign_dry_run` prints what signing would run.
    fn bundle(&mut self, sign_dry_run: bool) -> Result<bundle::Built, String>;
    fn sign_app(&mut self, app: &Path, identity: &str) -> Result<(), String>;
    fn disk_image(
        &mut self,
        app: &Path,
        note: Option<&Path>,
        version: &str,
        dmg: &Path,
    ) -> Result<(), String>;
    /// Sign the image, and notarize and staple it when asked. Returns
    /// whether it was notarized. Changes the file.
    fn finish_image(&mut self, dmg: &Path, identity: &str) -> Result<bool, String>;
}

/// The real steps, for one app.
struct Mac(&'static Edition);

impl Steps for Mac {
    fn identity(&mut self) -> Result<String, String> {
        developer_id::identity()
    }

    fn bundle(&mut self, sign_dry_run: bool) -> Result<bundle::Built, String> {
        bundle::run(&bundle::Options {
            host_only: false,
            example_app: false,
            sign_dry_run,
            // A release is never the check build.
            check_build: false,
            edition: self.0,
        })
    }

    fn sign_app(&mut self, app: &Path, identity: &str) -> Result<(), String> {
        developer_id::sign_app(app, identity)
    }

    fn disk_image(
        &mut self,
        app: &Path,
        note: Option<&Path>,
        version: &str,
        dmg: &Path,
    ) -> Result<(), String> {
        disk_image(self.0, app, note, version, dmg)
    }

    fn finish_image(&mut self, dmg: &Path, identity: &str) -> Result<bool, String> {
        developer_id::finish_image(dmg, identity)
    }
}

/// What a release is made from and where it goes.
pub struct Release<'a> {
    /// The app's name.
    pub name: &'a str,
    pub sign: bool,
    pub version: &'a str,
    pub build: &'a str,
    /// The first-open note; none for a release that will be notarized.
    pub note: Option<&'a Path>,
    /// Where the app looks for updates and the key it trusts, when set.
    pub updates: Option<&'a Updates>,
    /// The release folder, emptied first.
    pub out: &'a Path,
}

/// The update address and public key compiled into the app.
#[derive(Debug, PartialEq, Eq)]
pub struct Updates {
    pub url: String,
    pub key: String,
}

impl Updates {
    /// From `ISONOMIC_UPDATE_URL` and `ISONOMIC_UPDATE_KEY`, as the build
    /// compiles them in. `None` when neither is set. Anything the app would
    /// not take is an error: it would never update itself, and nothing in
    /// it could put that right afterwards.
    pub fn read(url: Option<String>, key: Option<String>) -> Result<Option<Self>, String> {
        let set = |value: Option<String>| value.filter(|value| !value.is_empty());
        let (url, key) = match (set(url), set(key)) {
            (None, None) => return Ok(None),
            (Some(url), Some(key)) => (url, key),
            _ => {
                return Err(format!(
                    "{ENV_URL} and {ENV_KEY} go together: only one is set"
                ))
            }
        };
        match updates::Config::new(url.clone(), &key) {
            // The key as publishing compares it; the app reads either form.
            Some(_) => Ok(Some(Self {
                url,
                key: key.trim().to_ascii_lowercase(),
            })),
            None => Err(format!(
                "the app would not take these update settings: {ENV_URL} is an https address that names a file, {ENV_KEY} is 64 hex digits"
            )),
        }
    }
}

pub fn run(edition: &'static Edition, sign: bool) -> Result<(), String> {
    let desktop = util::desktop_root();
    let out = desktop.join(edition.release_folder);
    if edition.test_sign_in {
        // Compiled into the window when set: a test version that updated
        // itself would turn into the app people download.
        std::env::remove_var(ENV_URL);
        std::env::remove_var(ENV_KEY);
    }
    let env = |name: &str| std::env::var(name).ok();
    let updates = Updates::read(env(ENV_URL), env(ENV_KEY))?;
    match &updates {
        Some(updates) => println!("updates: on, from {}", updates.url),
        None => println!("updates: off (no {ENV_URL}): this build never updates itself"),
    }
    let note = desktop.join(edition.first_open);
    let dmg = assemble(
        &mut Mac(edition),
        &Release {
            name: edition.name,
            sign,
            version: env!("CARGO_PKG_VERSION"),
            build: &release::build_number(&desktop),
            note: (!(sign && developer_id::notarizes())).then_some(&*note),
            updates: updates.as_ref(),
            out: &out,
        },
    )?;
    if !sign {
        release::notarize_dry_run(&dmg);
    }
    println!("release folder: {}", out.display());
    for entry in std::fs::read_dir(&out)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        println!(
            "  {:<48} {:>9}",
            entry.file_name().to_string_lossy(),
            util::megabytes(size)
        );
    }
    Ok(())
}

/// Make the release folder; returns the disk image. The order matters:
/// - a release asked to be signed needs its certificate, so that is asked
///   before the long build;
/// - the app is signed before it goes into the image;
/// - signing and stapling change the image, so they come before its hash.
pub fn assemble(steps: &mut dyn Steps, release: &Release) -> Result<PathBuf, String> {
    let identity = match release.sign {
        true => Some(steps.identity()?),
        false => None,
    };
    let built = steps.bundle(!release.sign)?;
    if let Some(identity) = &identity {
        steps.sign_app(&built.app, identity)?;
    }
    let (version, out) = (release.version, release.out);
    let _ = std::fs::remove_dir_all(out);
    std::fs::create_dir_all(out).map_err(|e| format!("creating {}: {e}", out.display()))?;

    let stem = file_stem(release.name, version, release.build);
    let dmg = out.join(format!("{stem}.dmg"));
    steps.disk_image(&built.app, release.note, version, &dmg)?;
    let notarized = match &identity {
        Some(identity) => steps.finish_image(&dmg, identity)?,
        None => false,
    };
    let signed = match identity {
        Some(_) => "developer-id",
        None => "ad-hoc",
    };
    let bytes = std::fs::read(&dmg).map_err(|e| format!("reading {}: {e}", dmg.display()))?;
    let hash = sha256_hex(&bytes);
    let name = format!("{stem}.dmg");
    std::fs::write(
        out.join(format!("{name}.sha256")),
        format!("{hash}  {name}\n"),
    )
    .map_err(|e| format!("writing the hash: {e}"))?;
    let arches: Vec<&str> = built
        .targets
        .iter()
        .map(|t| t.split('-').next().unwrap_or(t))
        .collect();
    let download = Download {
        file: &name,
        size: bytes.len() as u64,
        sha256: &hash,
        architectures: &arches,
        signed,
        notarized,
        updates: release.updates,
    };
    let manifest = manifest(release.name, version, release.build, &download);
    std::fs::write(out.join(format!("{stem}.json")), manifest)
        .map_err(|e| format!("writing the manifest: {e}"))?;
    if let Some(note) = release.note {
        std::fs::copy(note, out.join(FIRST_OPEN_NAME))
            .map_err(|e| format!("copying the first-open note: {e}"))?;
    }
    Ok(dmg)
}

/// `Isonomic-<version>-<build>`: stable, sortable, and carries the version.
pub fn file_stem(name: &str, version: &str, build: &str) -> String {
    format!("{}-{version}-{build}", name.replace(' ', "-"))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What the manifest says about the disk image.
pub struct Download<'a> {
    pub file: &'a str,
    pub size: u64,
    pub sha256: &'a str,
    pub architectures: &'a [&'a str],
    /// `ad-hoc` or `developer-id`.
    pub signed: &'a str,
    pub notarized: bool,
    pub updates: Option<&'a Updates>,
}

pub fn manifest(name: &str, version: &str, build: &str, download: &Download) -> String {
    let value = serde_json::json!({
        "name": name,
        "version": version,
        "build": build,
        "file": download.file,
        "size_bytes": download.size,
        "sha256": download.sha256,
        "minimum_macos": MINIMUM_MACOS,
        "architectures": download.architectures,
        "signed": download.signed,
        "notarized": download.notarized,
        "update_url": download.updates.map_or("", |updates| &updates.url),
        "update_key": download.updates.map_or("", |updates| &updates.key),
    });
    serde_json::to_string_pretty(&value).expect("a JSON value") + "\n"
}

/// A compressed disk image holding the app, a link to Applications and the
/// first-open note when there is one, with the app icon on the volume when the tools exist.
fn disk_image(
    edition: &Edition,
    app: &Path,
    note: Option<&Path>,
    version: &str,
    dmg: &Path,
) -> Result<(), String> {
    let name = edition.name;
    let stage: PathBuf = std::env::temp_dir().join(format!("isonomic-dmg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage).map_err(|e| format!("staging: {e}"))?;
    util::run_quiet(
        Command::new("ditto")
            .arg(app)
            .arg(stage.join(format!("{name}.app"))),
        "copying the app",
    )?;
    #[cfg(unix)]
    std::os::unix::fs::symlink("/Applications", stage.join("Applications"))
        .map_err(|e| format!("linking Applications: {e}"))?;
    if let Some(note) = note {
        std::fs::copy(note, stage.join(FIRST_OPEN_NAME)).map_err(|e| format!("the note: {e}"))?;
    }
    let icns = app.join(format!("Contents/Resources/{}.icns", release::ICON_NAME));
    if icns.is_file() {
        let _ = std::fs::copy(&icns, stage.join(".VolumeIcon.icns"));
    }
    let made = util::run(
        Command::new("hdiutil")
            .args(["create", "-quiet", "-ov", "-format", "UDZO", "-fs", "HFS+"])
            .arg("-volname")
            .arg(format!("{name} {version}"))
            .arg("-srcfolder")
            .arg(&stage)
            .arg(dmg),
        "making the disk image",
    );
    let _ = std::fs::remove_dir_all(&stage);
    made
}

#[cfg(test)]
#[path = "dist_tests.rs"]
mod tests;
