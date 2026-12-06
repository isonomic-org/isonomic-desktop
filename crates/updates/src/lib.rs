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
//! Where the feed is, and whose signature it must carry: [`config`].
//!
//! Two things keep a release that cannot be installed from being
//! downloaded over and over. Before a download, the folder the release
//! would be staged in is tried ([`Install::can_stage`]). After one, a
//! release that was refused is noted and left alone for a day
//! ([`refused`]).
//!
//! A relaunch that has begun is never undone by a check that was in
//! flight: a round changes the state only through `Updater::offer`, and
//! stages nothing once the relaunch has the install.
//!
//! Nothing here draws or names the interface library: the window follows
//! [`Updater::state`].

pub mod config;
pub mod feed;
pub mod fetch;
pub mod install;
pub mod refused;
pub mod relaunch;
pub mod verify;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::sync::watch;

use feed::{Feed, Machine, Release, Version};
use fetch::Source;
use install::Install;
use refused::Refused;

pub use config::{Config, ENV_KEY, ENV_URL};

/// How long after the window starts the first check runs.
pub const FIRST_CHECK_AFTER: Duration = Duration::from_secs(10);
/// How long between checks while the window stays open.
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
/// The largest feed read, and the largest signature.
pub const MAX_FEED_BYTES: u64 = 1024 * 1024;
pub const MAX_SIGNATURE_BYTES: u64 = 1024;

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
    /// What went wrong that the person should know and that still holds,
    /// in words for them. Network trouble is not one: the next check
    /// retries. Gone once a relaunch begins or a release is staged.
    pub problem: Option<String>,
    /// How many times a problem has been said. A failure that repeats in
    /// the same words is still a new one to tell when this has moved.
    pub problems: u64,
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
    /// The release that was downloaded and refused, if one was lately.
    refused: Refused,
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
            refused: Refused::in_folder(downloads),
            state: watch::channel(State::default()).0,
            busy: Mutex::new(()),
        })
    }

    /// The state, as it changes.
    pub fn state(&self) -> watch::Receiver<State> {
        self.state.subscribe()
    }

    fn relaunching(&self) -> bool {
        self.state.borrow().stage == Stage::Relaunching
    }

    fn busy(&self) -> MutexGuard<'_, ()> {
        self.busy
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A round's change of state. Never over a relaunch that has begun:
    /// the click decides from then on, whatever a check in flight finds.
    fn offer(&self, stage: Stage, version: &str) {
        self.state.send_if_modified(|state| {
            if state.stage == Stage::Relaunching {
                return false;
            }
            state.stage = stage;
            state.version = version.to_string();
            true
        });
    }

    /// Say `text` to the person. `again`: say it even when the same words
    /// are already on show, because the person just asked for something
    /// and should see it fail. A check in the background does not repeat
    /// itself.
    fn problem(&self, text: String, again: bool) {
        reports::log::line(&format!("update: {text}"));
        self.state.send_if_modified(|state| {
            if !again && state.problem.as_deref() == Some(text.as_str()) {
                return false;
            }
            state.problem = Some(text);
            state.problems += 1;
            true
        });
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
            .get(feed::signature_location(url), MAX_SIGNATURE_BYTES)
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
        self.refused.clear_downloads();
        std::fs::create_dir_all(&self.downloads)
            .map_err(|error| fetch::FetchError::Disk(error.kind().to_string()))?;
        let to = self.downloads.join(&release.file);
        let from = release.location(&self.config.url);
        self.source.download(from, to.clone(), release.size).await?;
        Ok(to)
    }

    /// One round: check, and if there is a later release that can be
    /// staged here and was not refused lately, download, verify and stage
    /// it. Ends with the state set.
    pub async fn round(&self) {
        if self.relaunching() {
            return;
        }
        let release = match self.latest().await {
            Ok(Some(release)) => release,
            Ok(None) => return self.rest(),
            Err(why) => {
                reports::log::line(&format!("update check: {why}"));
                return self.rest();
            }
        };
        // The click came while the feed was being read: it has the
        // staged copy now, and this round has nothing to add.
        if self.relaunching() {
            return;
        }
        let label = release.label();
        if self.is_staged(&release) {
            return self.offer(Stage::Ready, &label);
        }
        if self.refused.recently(&release) {
            reports::log::line(&format!(
                "update: {label} was refused before and is not downloaded again yet"
            ));
            return self.rest();
        }
        // Before the download, not after: a release that cannot be put
        // beside the installed copy is not worth fetching.
        if let Err(why) = self.install.can_stage() {
            self.problem(
                format!("Isonomic {label} is available but cannot be installed here: {why}."),
                false,
            );
            return self.rest();
        }
        reports::log::line(&format!("update: downloading {label}"));
        self.offer(Stage::Downloading, &label);
        match self.prepare(&release).await {
            Ok(()) => {
                reports::log::line(&format!("update: {label} is ready"));
                self.refused.forget();
                self.state
                    .send_if_modified(|state| state.problem.take().is_some());
                self.offer(Stage::Ready, &label);
            }
            Err(Trouble::Quiet(why)) => {
                reports::log::line(&format!("update: {label} not downloaded: {why}"));
                self.rest();
            }
            Err(Trouble::Shown(why)) => {
                self.refused.note(&release, &why);
                self.problem(
                    format!(
                        "Isonomic {label} was downloaded but not installed: {why}. \
                         Isonomic will try again later."
                    ),
                    false,
                );
                self.rest();
            }
        }
    }

    /// Download, verify and stage `release`. Nothing is staged once a
    /// relaunch has begun: the staged copy is the relaunch's from then on.
    pub async fn prepare(&self, release: &Release) -> Result<(), Trouble> {
        let archive = self.download(release).await.map_err(|error| match error {
            fetch::FetchError::Network(_) | fetch::FetchError::Status(_) => {
                Trouble::Quiet(error.to_string())
            }
            other => Trouble::Shown(other.to_string()),
        })?;
        let staged = verify::archive(&archive, release)
            .map_err(Trouble::Shown)
            .and_then(|()| {
                let _busy = self.busy();
                if self.relaunching() {
                    return Err(Trouble::Quiet("a relaunch has begun".into()));
                }
                self.install
                    .stage(&archive, release)
                    .map_err(Trouble::Shown)
            });
        // Staged or refused, the download has done its work.
        self.refused.clear_downloads();
        staged
    }

    fn is_staged(&self, release: &Release) -> bool {
        self.install.staged().is_some_and(|staged| {
            staged.build == release.build
                && staged.version == release.version
                && staged.sha256 == release.sha256
        })
    }

    /// What holds with nothing new: a release staged earlier stays on
    /// offer, else the window is up to date.
    fn resting(&self) -> (Stage, String) {
        let staged = self
            .install
            .staged()
            .filter(|staged| {
                Version::parse(&staged.version, &staged.build).is_some_and(|v| v > self.current)
            })
            .map(|staged| format!("{} ({})", staged.version, staged.build));
        match staged {
            Some(label) => (Stage::Ready, label),
            None => (Stage::UpToDate, String::new()),
        }
    }

    /// A round ends with nothing new.
    fn rest(&self) {
        let (stage, version) = self.resting();
        self.offer(stage, &version);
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
        // Held from before the state says so until the install is
        // replaced: a round in flight neither stages over the copy being
        // swapped in nor sees a relaunch it could still overtake.
        let _busy = self.busy();
        let mut version = String::new();
        let begun = self.state.send_if_modified(|state| {
            if state.stage != Stage::Ready {
                return false;
            }
            state.stage = Stage::Relaunching;
            // What was said before is about an earlier try.
            state.problem = None;
            version.clone_from(&state.version);
            true
        });
        if !begun {
            return Err("no update is ready".into());
        }
        let started = self
            .install
            .swap()
            .and_then(|swap| relaunch::start(&self.install, pid).inspect_err(|_| swap.undo()));
        if let Err(why) = &started {
            // The click's own: back to what holds, and said every time.
            let (stage, staged) = self.resting();
            self.state.send_modify(|state| {
                state.stage = stage;
                state.version = staged;
            });
            self.problem(
                format!(
                    "Isonomic could not relaunch into {version}: {why}. \
                     It is still running the version it started with."
                ),
                true,
            );
        }
        started
    }
}
