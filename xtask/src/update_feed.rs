// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The update feed a release publishes, from the manifests the release
//! build writes beside its downloads (`updates::feed` has the format).
//!
//! ```text
//! cargo xtask update-feed <folder>... [--base-url <url>] [--out <folder>]
//! ```
//!
//! Reads every `*.json` manifest in the folders (the release artifacts,
//! one folder per machine) and writes `updates.json` to `--out` (default:
//! the first folder). With `ISONOMIC_UPDATE_SIGNING_KEY` set it also
//! writes `updates.json.sig`; a window reads only a signed feed.
//! `--base-url` says where the downloads are published when that is not
//! beside the feed: another folder of the feed's own server. A window
//! takes no download from any other server.
//!
//! ```text
//! cargo xtask update-key <file>
//! ```
//!
//! Makes a new signing key in `<file>` (never overwriting one) and prints
//! its public key: the value of `ISONOMIC_UPDATE_KEY` for release builds.

use std::path::{Path, PathBuf};

use serde_json::Value;
use updates::{feed, verify};

/// The signing key, in hex: set where a feed is signed, nowhere else.
pub const ENV_SIGNING_KEY: &str = "ISONOMIC_UPDATE_SIGNING_KEY";
pub const FEED_FILE: &str = "updates.json";

pub struct Options {
    pub folders: Vec<PathBuf>,
    pub base_url: Option<String>,
    pub out: PathBuf,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let (mut folders, mut base_url, mut out) = (Vec::new(), None, None);
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || args.next().cloned().ok_or(format!("{arg} needs a value"));
            match arg.as_str() {
                "--base-url" => base_url = Some(value()?),
                "--out" => out = Some(PathBuf::from(value()?)),
                flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
                folder => folders.push(PathBuf::from(folder)),
            }
        }
        let first = folders
            .first()
            .cloned()
            .ok_or("update-feed needs the folders that hold the release manifests")?;
        Ok(Self {
            folders,
            base_url,
            out: out.unwrap_or(first),
        })
    }
}

/// The feed entries for every manifest in `folders`, newest release last.
pub fn entries(folders: &[PathBuf], base_url: Option<&str>) -> Result<Vec<Value>, String> {
    let mut entries = Vec::new();
    for folder in folders {
        let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
            .map_err(|e| format!("{}: {e}", folder.display()))?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "json"))
            .filter(|path| path.file_name().is_some_and(|name| name != FEED_FILE))
            .collect();
        files.sort();
        for file in files {
            let text =
                std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let manifest: Value =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
            let entry =
                feed::entry(&manifest, base_url).map_err(|e| format!("{}: {e}", file.display()))?;
            entries.push(entry);
        }
    }
    if entries.is_empty() {
        return Err("no release manifest found".into());
    }
    Ok(entries)
}

/// Write the feed, and its signature when `signing_key` is given. Signed
/// before anything is written, so a bad key leaves the folder as it was;
/// a signature from an earlier run never stays beside a new feed.
pub fn write(
    options: &Options,
    signing_key: Option<&str>,
) -> Result<(PathBuf, Option<PathBuf>), String> {
    let entries = entries(&options.folders, options.base_url.as_deref())?;
    let document = feed::document(entries);
    let signature = signing_key
        .map(|key| verify::sign(key, document.as_bytes()))
        .transpose()?;
    std::fs::create_dir_all(&options.out).map_err(|e| format!("{}: {e}", options.out.display()))?;
    let path = options.out.join(FEED_FILE);
    let signature_path = options.out.join(format!("{FEED_FILE}.sig"));
    match std::fs::remove_file(&signature_path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(format!("{}: {e}", signature_path.display()));
        }
        _ => {}
    }
    std::fs::write(&path, &document).map_err(|e| format!("{}: {e}", path.display()))?;
    let signature = match signature {
        Some(signature) => {
            std::fs::write(&signature_path, signature + "\n")
                .map_err(|e| format!("{}: {e}", signature_path.display()))?;
            Some(signature_path)
        }
        None => None,
    };
    Ok((path, signature))
}

pub fn run(options: &Options) -> Result<(), String> {
    let key = std::env::var(ENV_SIGNING_KEY)
        .ok()
        .filter(|k| !k.is_empty());
    let (feed, signature) = write(options, key.as_deref())?;
    println!("feed: {}", feed.display());
    match signature {
        Some(signature) => println!("signature: {}", signature.display()),
        None => println!("not signed ({ENV_SIGNING_KEY} is not set): no window will read it"),
    }
    Ok(())
}

/// Make a signing key in `file`, readable by its owner only.
pub fn new_key(file: &Path) -> Result<String, String> {
    let key = verify::new_signing_key()?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut created = options
        .open(file)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    std::io::Write::write_all(&mut created, format!("{key}\n").as_bytes())
        .map_err(|e| format!("{}: {e}", file.display()))?;
    verify::public_key_of(&key)
}

pub fn run_new_key(args: &[String]) -> Result<(), String> {
    let [file] = args else {
        return Err("update-key needs the file to keep the new key in".into());
    };
    let public = new_key(Path::new(file))?;
    println!("signing key kept in {file}: keep it private, and set it as {ENV_SIGNING_KEY} where feeds are signed");
    println!("public key, for release builds: ISONOMIC_UPDATE_KEY={public}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn artifacts(dir: &Path) -> Vec<PathBuf> {
        let (mac, linux) = (
            dir.join("isonomic-macos-universal"),
            dir.join("isonomic-linux-x64"),
        );
        std::fs::create_dir_all(&mac).unwrap();
        std::fs::create_dir_all(&linux).unwrap();
        // The Mac's manifest, exactly as the release build writes it.
        let download = crate::dist::Download {
            file: "Isonomic-0.9.1-231.dmg",
            size: 1000,
            sha256: HASH,
            architectures: &["x86_64", "aarch64"],
            signed: "ad-hoc",
            notarized: false,
            updates: None,
        };
        let manifest = crate::dist::manifest("Isonomic", "0.9.1", "231", &download);
        std::fs::write(mac.join("Isonomic-0.9.1-231.json"), manifest).unwrap();
        // The Linux one, as the packaging script writes it.
        let manifest = format!(
            r#"{{
  "name": "Isonomic", "version": "0.9.1", "build": "231",
  "file": "Isonomic-0.9.1-231-linux-x86_64.tar.gz", "size_bytes": 2000,
  "sha256": "{HASH}", "os": "linux", "architectures": ["x86_64"],
  "commit": "abc", "engine": true, "engine_commit": "def", "services": [], "signed": "none"
}}"#
        );
        std::fs::write(linux.join("Isonomic-0.9.1-231-linux-x86_64.json"), manifest).unwrap();
        vec![mac, linux]
    }

    #[test]
    fn the_release_manifests_become_a_signed_feed_a_window_takes() {
        let dir = tempfile::tempdir().unwrap();
        let key_file = dir.path().join("signing.key");
        let public = new_key(&key_file).unwrap();
        // A key is never overwritten.
        assert!(new_key(&key_file).is_err());
        let signing = std::fs::read_to_string(&key_file).unwrap();

        let options = Options {
            folders: artifacts(dir.path()),
            base_url: None,
            out: dir.path().join("published"),
        };
        let (feed_path, signature) = write(&options, Some(signing.trim())).unwrap();
        let bytes = std::fs::read(&feed_path).unwrap();
        let signature = std::fs::read_to_string(signature.unwrap()).unwrap();
        let key = verify::PublicKey::from_hex(&public).unwrap();
        assert_eq!(key.verify(&bytes, &signature), Ok(()));

        let read = feed::Feed::parse(&bytes).unwrap();
        assert_eq!(read.releases.len(), 2);
        let current = feed::Version::parse("0.9.0", "225").unwrap();
        let machine = |os: &str, arch: &str| feed::Machine {
            os: os.into(),
            arch: arch.into(),
            system: Some(vec![14, 0]),
        };
        let mac = read
            .newest_for(&machine("macos", "aarch64"), &current)
            .unwrap();
        assert_eq!(mac.file, "Isonomic-0.9.1-231.dmg");
        let linux = read
            .newest_for(&machine("linux", "x86_64"), &current)
            .unwrap();
        assert_eq!(linux.file, "Isonomic-0.9.1-231-linux-x86_64.tar.gz");
        assert!(read
            .newest_for(&machine("windows", "x86_64"), &current)
            .is_none());

        // Run again over its own output folder: the feed is not a manifest.
        let again = Options {
            folders: vec![options.out.clone(), options.folders[1].clone()],
            base_url: Some("https://updates.example/v0.9.1".into()),
            out: options.out.clone(),
        };
        // A bad key fails before anything is written.
        let before = std::fs::read(&feed_path).unwrap();
        assert!(write(&again, Some("abcd")).is_err());
        assert_eq!(std::fs::read(&feed_path).unwrap(), before);
        let (feed_path, signature) = write(&again, None).unwrap();
        assert_eq!(signature, None);
        // The first run's signature does not stay beside the new feed.
        assert!(!options.out.join(format!("{FEED_FILE}.sig")).exists());
        let read = feed::Feed::parse(&std::fs::read(feed_path).unwrap()).unwrap();
        assert_eq!(read.releases.len(), 1);
        assert_eq!(
            read.releases[0].location("https://updates.example/updates.json"),
            "https://updates.example/v0.9.1/Isonomic-0.9.1-231-linux-x86_64.tar.gz"
        );
    }

    #[test]
    fn the_options_are_read_and_a_folder_is_needed() {
        let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let options =
            Options::parse(&args(&["a", "--base-url", "https://x.example", "b"])).unwrap();
        assert_eq!(options.folders, [PathBuf::from("a"), PathBuf::from("b")]);
        assert_eq!(options.out, PathBuf::from("a"));
        assert_eq!(options.base_url.as_deref(), Some("https://x.example"));
        assert!(Options::parse(&args(&["--out", "x"])).is_err());
        assert!(Options::parse(&args(&["a", "--out"])).is_err());
        assert!(Options::parse(&args(&["a", "--nope"])).is_err());
        let empty = tempfile::tempdir().unwrap();
        assert!(entries(&[empty.path().to_path_buf()], None).is_err());
    }
}
