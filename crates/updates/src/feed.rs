// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The update feed: one JSON document that lists the downloads a release
//! published, and the rule for which of them, if any, this window takes.
//!
//! ```json
//! {
//!   "feed": 1,
//!   "releases": [
//!     {
//!       "name": "Isonomic",
//!       "version": "0.9.1",
//!       "build": "231",
//!       "file": "Isonomic-0.9.1-231-linux-x86_64.tar.gz",
//!       "size_bytes": 45812345,
//!       "sha256": "<64 hex digits>",
//!       "os": "linux",
//!       "architectures": ["x86_64"]
//!     }
//!   ]
//! }
//! ```
//!
//! An entry is the manifest the release build writes beside each download
//! ([`entry`] makes one from it), so the two cannot drift. Optional fields:
//! `url` (where the file is, when it is not beside the feed: a full
//! address or a path such as `/releases/0.9.1-231/<file>`; always on the
//! feed's own server, or the entry is not taken) and `minimum_macos`. Fields this window does not know are ignored, and an
//! entry it cannot read is skipped, so a later feed can say more.

use serde_json::{json, Value};

/// The feed format this window reads.
pub const FORMAT: u64 = 1;
/// The product a feed entry must name.
pub const APP_NAME: &str = "Isonomic";
/// The largest download taken: more is a mistake in the feed.
pub const MAX_DOWNLOAD_BYTES: u64 = 8 * 1024 * 1024 * 1024;

/// A version and its build number, ordered: a later version wins, then a
/// later build of the same version.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    numbers: Vec<u64>,
    build: u64,
}

impl Version {
    /// `version` as dotted numbers ("0.9.1") and `build` as a number.
    /// `None` for anything else, such as a build from a source tree
    /// ("dev"), which never updates itself.
    pub fn parse(version: &str, build: &str) -> Option<Self> {
        Some(Self {
            numbers: numbers(version)?,
            build: build.parse().ok()?,
        })
    }
}

/// Dotted numbers, such as a version: "14.2" is `[14, 2]`.
pub fn numbers(text: &str) -> Option<Vec<u64>> {
    if text.is_empty() {
        return None;
    }
    let mut numbers: Vec<u64> = text
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    // "1.0" and "1.0.0" are one version.
    while numbers.last() == Some(&0) {
        numbers.pop();
    }
    Some(numbers)
}

/// The machine a download has to suit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    /// `macos`, `linux` or `windows`.
    pub os: String,
    /// `x86_64` or `aarch64`.
    pub arch: String,
    /// The system's version, where an entry may ask for a minimum.
    pub system: Option<Vec<u64>>,
}

impl Machine {
    /// This machine. `system` is its version, when the caller has read it.
    pub fn this(system: Option<Vec<u64>>) -> Self {
        Self {
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            system,
        }
    }
}

/// One download in the feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub build: String,
    pub at: Version,
    /// The download's file name: a plain name, never a path.
    pub file: String,
    /// Where the file is, when it is not beside the feed. The updater
    /// takes it only from the feed's own server.
    pub url: Option<String>,
    pub size: u64,
    /// The file's SHA-256, 64 lowercase hex digits.
    pub sha256: String,
    pub os: String,
    pub architectures: Vec<String>,
    pub minimum_system: Option<Vec<u64>>,
}

impl Release {
    fn read(value: &Value) -> Option<Self> {
        let text = |key: &str| value[key].as_str().map(str::to_string);
        if value["name"].as_str()? != APP_NAME {
            return None;
        }
        let (version, build) = (text("version")?, text("build")?);
        let at = Version::parse(&version, &build)?;
        let file = text("file").filter(|file| plain_name(file))?;
        let size = value["size_bytes"]
            .as_u64()
            .filter(|size| (1..=MAX_DOWNLOAD_BYTES).contains(size))?;
        let sha256 = text("sha256").filter(|hash| {
            hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })?;
        let architectures = value["architectures"]
            .as_array()?
            .iter()
            .filter_map(|arch| arch.as_str().map(str::to_string))
            .collect();
        let minimum_system = match &value["minimum_macos"] {
            Value::Null => None,
            minimum => Some(numbers(minimum.as_str()?)?),
        };
        Some(Self {
            version,
            build,
            at,
            file,
            url: text("url"),
            size,
            sha256,
            os: text("os")?,
            architectures,
            minimum_system,
        })
    }

    /// "0.9.1 (231)", as a message names it.
    pub fn label(&self) -> String {
        format!("{} ({})", self.version, self.build)
    }

    fn suits(&self, machine: &Machine) -> bool {
        let new_enough = match (&self.minimum_system, &machine.system) {
            (Some(minimum), Some(system)) => system >= minimum,
            // A minimum this machine cannot be held to is not taken.
            (Some(_), None) => false,
            (None, _) => true,
        };
        self.os == machine.os && self.architectures.contains(&machine.arch) && new_enough
    }

    /// Where the download is: its own `url`, or the file beside the feed.
    pub fn location(&self, feed_url: &str) -> String {
        if let Some(url) = &self.url {
            // A path (`/releases/0.9.1-231/a.tar.gz`) is on the feed's
            // own server; `//host/...` names a server, so it is not one.
            if url.starts_with('/') && !url.starts_with("//") {
                if let Some(server) = crate::fetch::server(feed_url) {
                    return format!("{server}{url}");
                }
            }
            return url.clone();
        }
        let base = feed_url.split(['?', '#']).next().unwrap_or(feed_url);
        // The last slash of the path, never one of the "//" before the
        // server's name.
        let path = base.find("://").map_or(0, |scheme| scheme + 3);
        match base[path..].rfind('/') {
            Some(slash) => format!("{}{}", &base[..=path + slash], self.file),
            None => format!("{base}/{}", self.file),
        }
    }
}

/// Where the feed's signature is: the feed's own address with `.sig`
/// after its path, before any query.
pub fn signature_location(feed_url: &str) -> String {
    let end = feed_url.find(['?', '#']).unwrap_or(feed_url.len());
    let (address, rest) = feed_url.split_at(end);
    let query = rest.split('#').next().unwrap_or_default();
    format!("{address}.sig{query}")
}

/// A file name with no way out of the folder it is written to.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

/// A feed, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feed {
    pub releases: Vec<Release>,
}

impl Feed {
    /// Read a feed's bytes. An entry that cannot be read is left out.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let value: Value =
            serde_json::from_slice(bytes).map_err(|_| "the update feed is not JSON".to_string())?;
        if value["feed"].as_u64() != Some(FORMAT) {
            return Err("the update feed is not in a format this version reads".into());
        }
        let releases = value["releases"]
            .as_array()
            .ok_or("the update feed lists no releases")?
            .iter()
            .filter_map(Release::read)
            .collect();
        Ok(Self { releases })
    }

    /// Whether the feed still has the release `staged`: the same version,
    /// build and SHA-256, which is one download for one system. It was
    /// taken for this machine when it was staged, and that is not asked
    /// again: a system version that cannot be read at one launch does not
    /// withdraw a good copy.
    pub fn lists(&self, staged: &crate::install::Staged) -> bool {
        self.releases.iter().any(|release| {
            release.version == staged.version
                && release.build == staged.build
                && release.sha256 == staged.sha256
        })
    }

    /// The newest download for `machine` that is later than `current`.
    pub fn newest_for(&self, machine: &Machine, current: &Version) -> Option<&Release> {
        self.releases
            .iter()
            .filter(|release| release.suits(machine) && release.at > *current)
            .max_by(|a, b| a.at.cmp(&b.at))
    }
}

/// A feed entry from a release manifest. The Mac's manifest names no
/// system: it is the one with `minimum_macos`. `base_url`, when given, is
/// where the downloads are published, for a feed kept somewhere else.
pub fn entry(manifest: &Value, base_url: Option<&str>) -> Result<Value, String> {
    let mut entry = manifest.clone();
    let fields = entry
        .as_object_mut()
        .ok_or("a release manifest is a JSON object")?;
    if !fields.contains_key("os") {
        if !fields.contains_key("minimum_macos") {
            return Err("the manifest names no system".into());
        }
        fields.insert("os".into(), json!("macos"));
    }
    if let Some(base) = base_url {
        let file = fields.get("file").and_then(Value::as_str).unwrap_or("");
        let url = format!("{}/{file}", base.trim_end_matches('/'));
        fields.insert("url".into(), json!(url));
    }
    match Release::read(&entry) {
        Some(_) => Ok(entry),
        None => Err("the manifest is not a download this feed can list".into()),
    }
}

/// The feed document for `entries`, as it is published and signed.
pub fn document(entries: Vec<Value>) -> String {
    let feed = json!({ "feed": FORMAT, "releases": entries });
    serde_json::to_string_pretty(&feed).expect("a JSON value") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn manifest(version: &str, build: &str, os: &str, arch: &str) -> Value {
        let archive = if os == "windows" { "zip" } else { "tar.gz" };
        json!({
            "name": "Isonomic",
            "version": version,
            "build": build,
            "file": format!("Isonomic-{version}-{build}-{os}-{arch}.{archive}"),
            "size_bytes": 1234,
            "sha256": HASH,
            "os": os,
            "architectures": [arch],
            "commit": "abc",
            "signed": "none",
        })
    }

    fn feed(entries: Vec<Value>) -> Feed {
        Feed::parse(document(entries).as_bytes()).unwrap()
    }

    fn linux() -> Machine {
        Machine {
            os: "linux".into(),
            arch: "x86_64".into(),
            system: None,
        }
    }

    #[test]
    fn versions_order_by_number_then_build() {
        let v = |version, build| Version::parse(version, build).unwrap();
        assert!(v("0.10.0", "1") > v("0.9.9", "500"));
        assert!(v("0.9.0", "226") > v("0.9.0", "225"));
        assert!(v("1.0", "1") < v("1.0.1", "1"));
        assert!(v("0.10", "5") > v("0.10.0", "1"));
        assert_eq!(v("1.0", "3"), v("1.0.0", "3"));
        assert!(numbers("14") >= numbers("14.0"));
        assert_eq!(Version::parse("0.9.0", "dev"), None);
        assert_eq!(Version::parse("0.9.0-rc1", "3"), None);
        assert_eq!(Version::parse("", "3"), None);
    }

    #[test]
    fn the_newest_later_download_for_this_machine_is_taken() {
        let feed = feed(vec![
            manifest("0.9.1", "230", "linux", "x86_64"),
            manifest("0.9.2", "240", "linux", "x86_64"),
            manifest("0.9.3", "250", "linux", "aarch64"),
            manifest("0.9.3", "250", "windows", "x86_64"),
        ]);
        let current = Version::parse("0.9.0", "225").unwrap();
        let found = feed.newest_for(&linux(), &current).unwrap();
        assert_eq!(found.label(), "0.9.2 (240)");
        // Nothing later than what runs: nothing is offered, never an older one.
        let latest = Version::parse("0.9.2", "240").unwrap();
        assert_eq!(feed.newest_for(&linux(), &latest), None);
    }

    #[test]
    fn a_mac_download_needs_its_minimum_system() {
        let mut mac = manifest("0.9.1", "230", "macos", "x86_64");
        mac["minimum_macos"] = json!("13.0");
        mac["architectures"] = json!(["x86_64", "aarch64"]);
        let feed = feed(vec![mac]);
        let current = Version::parse("0.9.0", "225").unwrap();
        let machine = |system: Option<Vec<u64>>| Machine {
            os: "macos".into(),
            arch: "aarch64".into(),
            system,
        };
        assert!(feed
            .newest_for(&machine(Some(vec![14, 2])), &current)
            .is_some());
        assert!(feed
            .newest_for(&machine(Some(vec![12, 7, 1])), &current)
            .is_none());
        assert!(feed.newest_for(&machine(None), &current).is_none());
    }

    #[test]
    fn entries_that_cannot_be_trusted_are_left_out() {
        let mut path = manifest("0.9.1", "230", "linux", "x86_64");
        path["file"] = json!("../../etc/passwd");
        let mut hash = manifest("0.9.1", "231", "linux", "x86_64");
        hash["sha256"] = json!("ABC");
        let mut other = manifest("0.9.1", "232", "linux", "x86_64");
        other["name"] = json!("Other");
        let mut empty = manifest("0.9.1", "233", "linux", "x86_64");
        empty["size_bytes"] = json!(0);
        assert!(feed(vec![path, hash, other, empty]).releases.is_empty());
        assert!(Feed::parse(b"<html>").is_err());
        assert!(Feed::parse(br#"{"feed": 2, "releases": []}"#).is_err());
    }

    #[test]
    fn a_download_is_beside_the_feed_unless_it_says_where() {
        let mut feed_entry = manifest("0.9.1", "230", "linux", "x86_64");
        let release = Release::read(&feed_entry).unwrap();
        assert_eq!(
            release.location("https://updates.example/stable/updates.json?x=1"),
            "https://updates.example/stable/Isonomic-0.9.1-230-linux-x86_64.tar.gz"
        );
        // An address with no path is never configured (`Config::new`);
        // even so, its download is on its server, not on one named
        // after the file.
        for bare in ["https://updates.example", "https://updates.example?x=1"] {
            assert_eq!(
                release.location(bare),
                "https://updates.example/Isonomic-0.9.1-230-linux-x86_64.tar.gz"
            );
        }
        // The signature is beside the feed, asked for as the feed is.
        let feed = "https://updates.example/stable/updates.json";
        assert_eq!(signature_location(feed), format!("{feed}.sig"));
        assert_eq!(
            signature_location(&format!("{feed}?x=1&y=/a.b")),
            format!("{feed}.sig?x=1&y=/a.b")
        );
        assert_eq!(
            signature_location(&format!("{feed}?x=1#top")),
            format!("{feed}.sig?x=1")
        );
        assert_eq!(
            signature_location(&format!("{feed}#top")),
            format!("{feed}.sig")
        );
        feed_entry["url"] = json!("https://files.example/a.tar.gz");
        let release = Release::read(&feed_entry).unwrap();
        assert_eq!(
            release.location("https://updates.example/updates.json"),
            "https://files.example/a.tar.gz"
        );
        feed_entry["url"] = json!("/releases/0.9.1-231/a.tar.gz");
        let release = Release::read(&feed_entry).unwrap();
        assert_eq!(
            release.location("https://updates.example:8443/updates/stable.json?x=1"),
            "https://updates.example:8443/releases/0.9.1-231/a.tar.gz"
        );
        // Two slashes name a server: taken as written, then refused by
        // the same-server rule.
        feed_entry["url"] = json!("//files.example/a.tar.gz");
        let release = Release::read(&feed_entry).unwrap();
        assert_eq!(
            release.location("https://updates.example/updates.json"),
            "//files.example/a.tar.gz"
        );
    }

    #[test]
    fn a_release_manifest_becomes_a_feed_entry() {
        // The Mac's manifest, as the release build writes it.
        let mac = json!({
            "name": "Isonomic", "version": "0.9.1", "build": "230",
            "file": "Isonomic-0.9.1-230.dmg", "size_bytes": 99, "sha256": HASH,
            "minimum_macos": "13.0", "architectures": ["x86_64", "aarch64"],
            "signed": "ad-hoc", "notarized": false,
        });
        let made = entry(&mac, Some("https://files.example/v0.9.1/")).unwrap();
        assert_eq!(made["os"], "macos");
        assert_eq!(
            made["url"],
            "https://files.example/v0.9.1/Isonomic-0.9.1-230.dmg"
        );
        let linux = entry(&manifest("0.9.1", "230", "linux", "x86_64"), None).unwrap();
        assert_eq!(linux["url"], Value::Null);
        assert!(entry(&json!({"name": "Isonomic"}), None).is_err());
        assert_eq!(feed(vec![made, linux]).releases.len(), 2);
    }
}
