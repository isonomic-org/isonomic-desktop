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
//! Updates come from that one place: a download or a redirect on any
//! other server is not taken ([`fetch::same_server`]).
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
pub mod schedule;
mod state;
pub mod verify;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::watch;

use feed::{Feed, Machine, Release, Version};
use fetch::Source;
use install::{Install, StageError};
use refused::Refused;

pub use config::{Config, ENV_KEY, ENV_URL};
pub use schedule::{CHECK_EVERY, FIRST_CHECK_AFTER};
pub use state::{Stage, State};

/// The state as it changes, for whoever shows it.
pub type States = watch::Receiver<State>;

/// The largest feed read, and the largest signature.
pub const MAX_FEED_BYTES: u64 = 1024 * 1024;
pub const MAX_SIGNATURE_BYTES: u64 = 1024;

/// How a notice says the install folder cannot be written.
const UNWRITABLE: &str = install::UNWRITABLE;

/// What is said of the release `label` that was refused for `why`.
fn not_installed(label: &str, why: &str) -> String {
    match why.trim() {
        "" => format!("Isonomic {label} was not installed. Isonomic will try again later."),
        reason => {
            format!("Isonomic {label} was not installed: {reason}. Isonomic will try again later.")
        }
    }
}

/// Why one round ended without a release ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// Worth a line in the log only; the next check tries again.
    Quiet(String),
    /// The download did not arrive, for a reason on this machine or in
    /// the address: the person should know, and the next check tries
    /// again.
    NotDownloaded(String),
    /// The download arrived and checked out, but this machine could not
    /// keep it (the folder cannot be written, the disk is full): the
    /// person should know, and the next check tries again.
    NotInstalled(String),
    /// What the server sent is not the release the feed lists, or cannot
    /// be unpacked: the person should know, and the release is left alone
    /// for a while.
    Refused(String),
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
    pub fn state(&self) -> States {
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
            state.missed.clear();
            true
        });
    }

    /// Say `text` about the release `about` to the person, from a check
    /// in the background, which does not repeat itself: the same words
    /// already on show are not said again.
    /// Never over a relaunch that has begun: what a check in flight
    /// finds from then on is a line in the log only.
    fn problem(&self, about: &str, text: String) {
        reports::log::line(&format!("update: {text}"));
        self.state
            .send_if_modified(|state| state.stage != Stage::Relaunching && state.say(about, text));
    }

    /// The feed was read and `newest` is the release it has for this
    /// machine, if any. A problem said about any other release no longer
    /// holds and goes, unless it is about the one still on offer.
    fn settle(&self, newest: Option<&str>) {
        let _busy = self.busy();
        let (stage, offered) = self.resting();
        let offered = (stage == Stage::Ready).then_some(offered);
        self.state.send_if_modified(|state| {
            state.settle(|about| newest == Some(about) || offered.as_deref() == Some(about))
        });
    }

    /// Check: the newest release for this machine that is later than what
    /// runs, from a feed whose signature verifies. `Ok(None)`: up to date.
    pub async fn latest(&self) -> Result<Option<Release>, String> {
        let feed = self.feed().await?;
        Ok(feed.newest_for(&self.machine, &self.current).cloned())
    }

    /// The feed, read and verified, with only the releases on its own
    /// server.
    async fn feed(&self) -> Result<Feed, String> {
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
        let mut feed = Feed::parse(&feed)?;
        // A download is taken from the feed's own server, wherever a
        // signed entry says it is.
        feed.releases
            .retain(|release| fetch::same_server(&release.location(url), url));
        Ok(feed)
    }

    /// A staged release the feed no longer has for this machine was
    /// withdrawn: it is no longer offered. Not once a relaunch has it.
    fn withdraw(&self, feed: &Feed) {
        let _busy = self.busy();
        let Some(staged) = self.install.staged() else {
            return;
        };
        if self.relaunching() || feed.lists(&staged) {
            return;
        }
        reports::log::line(&format!(
            "update: {} ({}) is no longer in the feed and is not offered",
            staged.version, staged.build
        ));
        self.install.discard_staged();
        // Said while the folder is still held, so a click never finds a
        // button for a copy that is gone.
        let (stage, version) = self.resting();
        self.offer(stage, &version);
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
        // A connection that closed early can look like the end of the
        // file: fewer bytes than the feed lists is a download that did
        // not arrive, not a release to refuse.
        let arrived = std::fs::metadata(&to).map_or(0, |file| file.len());
        if arrived < release.size {
            let _ = std::fs::remove_file(&to);
            return Err(fetch::FetchError::Network(format!(
                "the download ended after {arrived} of {} bytes",
                release.size
            )));
        }
        Ok(to)
    }

    /// One round: check, and if there is a later release that can be
    /// staged here and was not refused lately, download, verify and stage
    /// it. Ends with the state set.
    pub async fn round(&self) {
        if self.relaunching() {
            return;
        }
        let feed = self.feed().await;
        let read = feed.is_ok();
        self.state.send_if_modified(|state| state.checked(read));
        let feed = match feed {
            Ok(feed) => {
                self.withdraw(&feed);
                Ok(feed.newest_for(&self.machine, &self.current).cloned())
            }
            Err(why) => Err(why),
        };
        let release = match feed {
            Ok(Some(release)) => release,
            Ok(None) => {
                // Nothing later, or the release was withdrawn: what was
                // said about it is over.
                self.settle(None);
                return self.rest();
            }
            // The feed was not read: nothing is known to have changed.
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
        self.settle(Some(&label));
        if self.is_staged(&release) {
            return self.offer(Stage::Ready, &label);
        }
        // Still not installed, and still said so, after a relaunch too.
        if let Some(why) = self.refused.recently(&release) {
            reports::log::line(&format!(
                "update: {label} was refused before and is not downloaded again yet"
            ));
            self.problem(&label, not_installed(&label, &why));
            return self.rest();
        }
        // Before the download, not after: a release that cannot be put
        // beside the installed copy is not worth fetching.
        if let Err(why) = self.install.can_stage() {
            self.problem(
                &label,
                format!("Isonomic {label} is available but cannot be installed here: {why}."),
            );
            return self.rest();
        }
        // The folder can be written now: a notice that it could not be
        // no longer holds, whatever becomes of the download.
        self.state
            .send_if_modified(|state| state.settle_where(|said| said.contains(UNWRITABLE)));
        reports::log::line(&format!("update: downloading {label}"));
        // A release staged earlier stays on offer, and can be clicked,
        // until this one has taken its place.
        {
            let _busy = self.busy();
            if self.resting().0 != Stage::Ready {
                self.offer(Stage::Downloading, &label);
            }
        }
        match self.prepare(&release).await {
            Ok(()) => {
                reports::log::line(&format!("update: {label} is ready"));
                self.refused.forget();
            }
            Err(Trouble::Quiet(why)) => {
                reports::log::line(&format!("update: {label} not downloaded: {why}"));
                self.rest();
                // Not up to date, though: About says so until a round ends
                // another way.
                self.state.send_if_modified(|state| {
                    state.missed = label;
                    true
                });
            }
            Err(Trouble::NotInstalled(why)) => {
                self.problem(
                    &label,
                    format!("Isonomic {label} is available but cannot be installed here: {why}."),
                );
                self.rest();
            }
            Err(Trouble::NotDownloaded(why)) => {
                self.problem(
                    &label,
                    format!(
                        "Isonomic {label} could not be downloaded: {why}. \
                         Isonomic will try again at the next check."
                    ),
                );
                self.rest();
            }
            Err(Trouble::Refused(why)) => {
                self.refused.note(&release, &why);
                self.problem(&label, not_installed(&label, &why));
                self.rest();
            }
        }
    }

    /// Download, verify and stage `release`, and offer it once staged.
    /// Nothing is staged once a relaunch has begun: the staged copy is the
    /// relaunch's from then on.
    pub async fn prepare(&self, release: &Release) -> Result<(), Trouble> {
        use fetch::FetchError;
        let archive = self.download(release).await.map_err(|error| match error {
            FetchError::Network(_) | FetchError::Status(_) => Trouble::Quiet(error.to_string()),
            // Nothing arrived: this machine could not keep it, or the
            // address led away from the feed's server.
            FetchError::Disk(_) | FetchError::NotAllowed => {
                Trouble::NotDownloaded(error.to_string())
            }
            // The server sent more than the signed feed lists: not the
            // release, however many times it is asked for.
            FetchError::TooLarge => Trouble::Refused(format!(
                "the server sent more than the {} bytes the release lists",
                release.size
            )),
        })?;
        let staged = verify::archive(&archive, release)
            .map_err(Trouble::Refused)
            .and_then(|()| {
                let _busy = self.busy();
                if self.relaunching() {
                    return Err(Trouble::Quiet("a relaunch has begun".into()));
                }
                self.install
                    .stage(&archive, release)
                    .map_err(|error| match error {
                        StageError::Refused(why) => Trouble::Refused(why),
                        StageError::Disk(why) => Trouble::NotInstalled(why),
                    })?;
                // Offered while the folder is still held: a click from
                // here on is for this release, by its own name.
                self.state.send_if_modified(State::settled);
                self.offer(Stage::Ready, &release.label());
                Ok(())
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

    /// A round ends with nothing new. Read and said while the folder is
    /// held, so a swap half done is never taken for nothing staged.
    fn rest(&self) {
        let _busy = self.busy();
        let (stage, version) = self.resting();
        self.offer(stage, &version);
    }

    /// The click: put the staged release in place and start the waiter
    /// that opens it once the process `pid` (this one) has ended. `Ok`:
    /// quit now. `Err`: the installed copy is as it was. A relaunch that
    /// began and failed is in the state, as the click's answer; a click
    /// that found nothing ready (the button it was made on is out of
    /// date) changes nothing and has nothing to say. Renames files and
    /// starts a program: call it off the foreground thread.
    pub fn relaunch(&self, pid: u32) -> Result<(), String> {
        // Held from before the state says so until the install is
        // replaced: a round in flight neither stages over the copy being
        // swapped in nor sees a relaunch it could still overtake.
        let _busy = self.busy();
        // What is staged is what the click installs, and what it is
        // named by, whatever the button said.
        let (stage, version) = self.resting();
        let begun = self.state.send_if_modified(|state| {
            if state.stage != Stage::Ready {
                return false;
            }
            if stage != Stage::Ready {
                // The button is out of date: the staged copy went since
                // it was drawn. Quietly what holds.
                state.stage = stage;
                state.version.clear();
                return true;
            }
            state.stage = Stage::Relaunching;
            state.version.clone_from(&version);
            // What was said before is about an earlier try.
            state.settled();
            true
        });
        if !begun || stage != Stage::Ready {
            return Err("no update is ready".into());
        }
        let started = self
            .install
            .swap()
            .and_then(|swap| relaunch::start(&self.install, pid).inspect_err(|_| swap.undo()));
        if let Err(why) = &started {
            // The click's own: back to what holds, and said every time.
            let text = format!(
                "Isonomic could not relaunch into {version}: {why}. \
                 It is still running the version it started with."
            );
            reports::log::line(&format!("update: {text}"));
            let resting = self.resting();
            self.state
                .send_modify(|state| state.click_failed(resting, &version, text));
        }
        started
    }
}
