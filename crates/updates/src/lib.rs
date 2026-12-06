// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! In-app updates. The window looks for a later release when it starts
//! and every few hours after, downloads it in the background, checks it,
//! and only then offers to relaunch into it.
//!
//! - **Check** ([`Updater::latest`]): fetch the feed and its signature,
//!   verify the signature with the key this build carries, and pick the
//!   newest download for this machine that is later than what runs
//!   ([`feed`], [`verify`]).
//! - **Download** ([`Updater::download`]): into the Capsule's `updates`
//!   folder, never more bytes than the feed lists ([`fetch`]).
//! - **Verify** ([`verify::archive`]): the file's size and SHA-256 against
//!   the signed feed.
//! - **Stage**, then at the click **relaunch** ([`Updater::relaunch`]):
//!   [`install`] and [`relaunch`].
//!
//! Where: [`Config::configured`]. A release sets `ISONOMIC_UPDATE_URL`
//! (the feed's address) and `ISONOMIC_UPDATE_KEY` (the signer's public
//! key) when it compiles the window; a test build may set the same names
//! when it runs. A compiled key is never replaced at run time. Without an
//! address and a key, nothing is checked and nothing is fetched.
//!
//! Nothing here draws or names the interface library: the window follows
//! [`Updater::state`].

pub mod feed;
pub mod fetch;
pub mod install;
pub mod relaunch;
pub mod verify;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::watch;

use feed::{Feed, Machine, Release, Version};
use fetch::Source;
use install::Install;
use verify::PublicKey;

/// The environment variables a release compiles in, and a test build may
/// set at run time instead.
pub const ENV_URL: &str = "ISONOMIC_UPDATE_URL";
pub const ENV_KEY: &str = "ISONOMIC_UPDATE_KEY";
/// How long after the window starts the first check runs.
pub const FIRST_CHECK_AFTER: Duration = Duration::from_secs(10);
/// How long between checks while the window stays open.
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
/// The largest feed read, and the largest signature.
pub const MAX_FEED_BYTES: u64 = 1024 * 1024;
pub const MAX_SIGNATURE_BYTES: u64 = 1024;

/// Where the feed is and whose signature it must carry.
#[derive(Clone)]
pub struct Config {
    pub url: String,
    pub key: PublicKey,
}

impl Config {
    /// What this build is configured with. `None` without an address
    /// that may be reached and a key: an unsigned feed is never read.
    pub fn configured() -> Option<Self> {
        let env = |name: &str| std::env::var(name).ok();
        Self::choose(
            (env(ENV_URL), env(ENV_KEY)),
            (
                option_env!("ISONOMIC_UPDATE_URL"),
                option_env!("ISONOMIC_UPDATE_KEY"),
            ),
        )
    }

    /// The address and key to use, from the run-time variables and what
    /// the release compiled in.
    ///
    /// - The address: the run-time one when set (a test build's feed),
    ///   else the compiled one.
    /// - The key: the compiled one whenever there is one. A run-time key
    ///   counts only in a build that compiled none, so a release cannot
    ///   be pointed from its environment at a feed someone else signed.
    fn choose(
        run_time: (Option<String>, Option<String>),
        compiled: (Option<&str>, Option<&str>),
    ) -> Option<Self> {
        let set = |value: Option<String>| value.filter(|v| !v.is_empty());
        let built = |value: Option<&str>| set(value.map(String::from));
        let url = set(run_time.0).or_else(|| built(compiled.0))?;
        let key = built(compiled.1).or_else(|| set(run_time.1))?;
        Self::new(url, &key)
    }

    pub fn new(url: String, key: &str) -> Option<Self> {
        let key = PublicKey::from_hex(key)?;
        reports::send::allowed(&url).then_some(Self { url, key })
    }
}

/// How far an update has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    /// Nothing later than what runs, as far as is known.
    #[default]
    UpToDate,
    /// A later release is being downloaded and checked.
    Downloading,
    /// A later release is verified and staged: a relaunch opens it.
    Ready,
    /// The relaunch has begun.
    Relaunching,
}

/// What the window shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct State {
    pub stage: Stage,
    /// The release in question, as "0.9.1 (231)"; empty when up to date.
    pub version: String,
    /// The last thing that went wrong that the person should know, in
    /// words for them. Network trouble is not one: the next check retries.
    pub problem: Option<String>,
}

/// Why one round ended without a release ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// Worth a line in the log only; the next check tries again.
    Quiet(String),
    /// The person should know.
    Shown(String),
}

pub struct Updater {
    config: Config,
    source: Arc<dyn Source>,
    install: Install,
    current: Version,
    machine: Machine,
    /// Where a download is kept until it is staged.
    downloads: PathBuf,
    state: watch::Sender<State>,
    /// Held while the staging folder is written or the install replaced.
    busy: Mutex<()>,
}

impl Updater {
    /// An updater for the copy at `install`, which runs `current`.
    /// `downloads` is a folder of its own, such as the Capsule's `updates`.
    pub fn new(
        config: Config,
        source: Arc<dyn Source>,
        install: Install,
        current: Version,
        machine: Machine,
        downloads: &Path,
    ) -> Arc<Self> {
        Arc::new(Self {
            config,
            source,
            install,
            current,
            machine,
            downloads: downloads.to_path_buf(),
            state: watch::channel(State::default()).0,
            busy: Mutex::new(()),
        })
    }

    /// The state, as it changes.
    pub fn state(&self) -> watch::Receiver<State> {
        self.state.subscribe()
    }

    fn set(&self, stage: Stage, version: &str) {
        self.state.send_modify(|state| {
            state.stage = stage;
            state.version = version.to_string();
        });
    }

    fn problem(&self, text: String) {
        reports::log::line(&format!("update: {text}"));
        self.state.send_modify(|state| state.problem = Some(text));
    }

    /// Check: the newest release for this machine that is later than what
    /// runs, from a feed whose signature verifies. `Ok(None)`: up to date.
    pub async fn latest(&self) -> Result<Option<Release>, String> {
        let url = &self.config.url;
        let feed = self
            .source
            .get(url.clone(), MAX_FEED_BYTES)
            .await
            .map_err(|error| format!("the feed was not read: {error}"))?;
        let signature = self
            .source
            .get(format!("{url}.sig"), MAX_SIGNATURE_BYTES)
            .await
            .map_err(|error| format!("the feed's signature was not read: {error}"))?;
        let signature = String::from_utf8(signature).map_err(|_| "the signature is not text")?;
        self.config
            .key
            .verify(&feed, &signature)
            .map_err(|error| format!("the feed is not trusted: {error}"))?;
        let feed = Feed::parse(&feed)?;
        Ok(feed.newest_for(&self.machine, &self.current).cloned())
    }

    /// Download `release` into the downloads folder: the file's path.
    pub async fn download(&self, release: &Release) -> Result<PathBuf, fetch::FetchError> {
        // Only one download is ever kept.
        let _ = std::fs::remove_dir_all(&self.downloads);
        std::fs::create_dir_all(&self.downloads)
            .map_err(|error| fetch::FetchError::Disk(error.kind().to_string()))?;
        let to = self.downloads.join(&release.file);
        let from = release.location(&self.config.url);
        self.source.download(from, to.clone(), release.size).await?;
        Ok(to)
    }

    /// One round: check, and if there is a later release, download, verify
    /// and stage it. Ends with the state set.
    pub async fn round(&self) {
        if self.state.borrow().stage == Stage::Relaunching {
            return;
        }
        let release = match self.latest().await {
            Ok(Some(release)) => release,
            Ok(None) => return self.settle(),
            Err(why) => {
                reports::log::line(&format!("update check: {why}"));
                return self.settle();
            }
        };
        let label = release.label();
        if self.is_staged(&release) {
            return self.set(Stage::Ready, &label);
        }
        reports::log::line(&format!("update: downloading {label}"));
        self.set(Stage::Downloading, &label);
        match self.prepare(&release).await {
            Ok(()) => {
                reports::log::line(&format!("update: {label} is ready"));
                self.set(Stage::Ready, &label);
            }
            Err(Trouble::Quiet(why)) => {
                reports::log::line(&format!("update: {label} not downloaded: {why}"));
                self.settle();
            }
            Err(Trouble::Shown(why)) => {
                self.problem(format!(
                    "Isonomic {label} was downloaded but not installed: {why}. \
                     Isonomic will try again later."
                ));
                self.settle();
            }
        }
    }

    /// Download, verify and stage `release`.
    pub async fn prepare(&self, release: &Release) -> Result<(), Trouble> {
        let archive = self.download(release).await.map_err(|error| match error {
            fetch::FetchError::Network(_) | fetch::FetchError::Status(_) => {
                Trouble::Quiet(error.to_string())
            }
            other => Trouble::Shown(other.to_string()),
        })?;
        let staged = verify::archive(&archive, release).and_then(|()| {
            let _busy = self
                .busy
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            self.install.stage(&archive, release)
        });
        // Staged or refused, the download has done its work.
        let _ = std::fs::remove_dir_all(&self.downloads);
        staged.map_err(Trouble::Shown)
    }

    fn is_staged(&self, release: &Release) -> bool {
        self.install.staged().is_some_and(|staged| {
            staged.build == release.build
                && staged.version == release.version
                && staged.sha256 == release.sha256
        })
    }

    /// With nothing new this round: a release staged earlier stays on
    /// offer, else the window is up to date.
    fn settle(&self) {
        let staged = self
            .install
            .staged()
            .filter(|staged| {
                Version::parse(&staged.version, &staged.build).is_some_and(|v| v > self.current)
            })
            .map(|staged| format!("{} ({})", staged.version, staged.build));
        match staged {
            Some(label) => self.set(Stage::Ready, &label),
            None => self.set(Stage::UpToDate, ""),
        }
    }

    /// Check now and every [`CHECK_EVERY`] after, on a thread of its own,
    /// for as long as the window runs.
    pub fn run(self: &Arc<Self>) -> std::io::Result<()> {
        let updater = Arc::clone(self);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        std::thread::Builder::new()
            .name("isonomic-updates".into())
            .spawn(move || {
                updater.install.clean(&updater.current);
                runtime.block_on(async {
                    tokio::time::sleep(FIRST_CHECK_AFTER).await;
                    loop {
                        updater.round().await;
                        tokio::time::sleep(CHECK_EVERY).await;
                    }
                })
            })
            .map(drop)
    }

    /// The click: put the staged release in place and start the waiter
    /// that opens it once the process `pid` (this one) has ended. `Ok`:
    /// quit now. `Err`:
    /// the installed copy is as it was, and the state says what happened.
    /// Renames files and starts a program: call it off the foreground
    /// thread.
    pub fn relaunch(&self, pid: u32) -> Result<(), String> {
        let version = {
            let state = self.state.borrow();
            if state.stage != Stage::Ready {
                return Err("no update is ready".into());
            }
            state.version.clone()
        };
        self.set(Stage::Relaunching, &version);
        let started = {
            let _busy = self
                .busy
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            self.install
                .swap()
                .and_then(|swap| relaunch::start(&self.install, pid).inspect_err(|_| swap.undo()))
        };
        if let Err(why) = &started {
            self.problem(format!(
                "Isonomic could not relaunch into {version}: {why}. \
                 It is still running the version it started with."
            ));
            self.settle();
        }
        started
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://updates.example/stable/updates.json";

    fn key(seed: u8) -> String {
        let signing = verify::hex(&[seed; 32]);
        verify::public_key_of(&signing).unwrap()
    }

    #[test]
    fn updates_need_an_address_and_a_key_and_a_compiled_key_always_wins() {
        let (ours, theirs) = (key(1), key(2));
        let some = |text: &str| Some(text.to_string());
        let chosen = |run_time: (Option<String>, Option<String>), compiled| {
            Config::choose(run_time, compiled).map(|c| (c.url, c.key))
        };
        let ours_key = PublicKey::from_hex(&ours).unwrap();
        let theirs_key = PublicKey::from_hex(&theirs).unwrap();

        // A release: what it compiled in.
        let release = (Some(URL), Some(ours.as_str()));
        assert_eq!(
            chosen((None, None), release),
            Some((URL.into(), ours_key.clone()))
        );
        // Pointed elsewhere at run time, it still trusts only its own key.
        let local = "http://127.0.0.1:8000/updates.json";
        assert_eq!(
            chosen((some(local), some(&theirs)), release),
            Some((local.into(), ours_key))
        );
        // A test build compiled nothing and is told both when it runs.
        assert_eq!(
            chosen((some(local), some(&theirs)), (None, None)),
            Some((local.into(), theirs_key))
        );
        // No key, no address, a bad key or a plain-HTTP address: off.
        assert!(chosen((some(URL), None), (None, None)).is_none());
        assert!(chosen((None, some(&theirs)), (None, Some(""))).is_none());
        assert!(chosen((some(URL), some("abcd")), (None, None)).is_none());
        let plain = "http://updates.example/updates.json";
        assert!(chosen((some(plain), some(&theirs)), (None, None)).is_none());
    }
}
