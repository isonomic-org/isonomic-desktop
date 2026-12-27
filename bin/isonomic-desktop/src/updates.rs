// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! In-app updates in the window: the updater (`updates` crate) joined to
//! the button in the window's bar (`shell::updates`).
//!
//! Updates are on only for a release that was built with a feed address
//! and its key, carries a build number, and runs from an installed copy.
//! The first check runs shortly after the window opens, then every few
//! hours. A click on "Relaunch to update" puts the new version in place,
//! then quits as Quit does, which stops the engine in order; the new
//! version opens once this one has gone.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use isonomic_client::Client;
use reports::guard::LaunchGuard;
use shell::updates::{UpdateStage, UpdateStatus};
use shell::{lifecycle, Shell};
use ui::{App, AppContext as _, AsyncApp, Context, WeakEntity};
use updates::feed::{numbers, Machine, Version};
use updates::install::{Install, Os};
use updates::{Config, Stage, State, States, Updater};

/// What the bar's button shows for the updater's state.
fn status(state: &State) -> UpdateStatus {
    UpdateStatus {
        stage: match state.stage {
            Stage::UpToDate => UpdateStage::None,
            Stage::Downloading => UpdateStage::Available,
            Stage::Ready => UpdateStage::Ready,
            Stage::Relaunching => UpdateStage::Relaunching,
        },
        version: state.version.clone(),
        problem: state.problem.clone(),
        problems: state.problems,
        failed_clicks: state.failed_clicks,
        click_answer: state.click_answer.clone(),
        unchecked: state.unchecked,
        missed: state.missed.clone(),
    }
}

/// Whether this build may update itself. The test version never does,
/// whatever the run-time variables say: the ordinary build it would take
/// is the app people download, and the test sign-in would be gone.
const UPDATES_ALLOWED: bool = !cfg!(feature = "test-sign-in");

/// The updater for this window, started; `None`, with a line in the log,
/// when this copy does not update itself. Reads files and may run the
/// system's version program: called off the foreground thread.
fn updater(config: Config, downloads: PathBuf) -> Option<Arc<Updater>> {
    let off = |why: &str| {
        reports::log::line(&format!("updates are off: {why}"));
        None
    };
    if !UPDATES_ALLOWED {
        return off("the test version never updates");
    }
    let Some(current) = Version::parse(env!("CARGO_PKG_VERSION"), env!("ISONOMIC_REPORT_BUILD"))
    else {
        return off("this build has no build number");
    };
    let install = Os::this()
        .zip(std::env::current_exe().ok())
        .and_then(|(os, exe)| Install::find(os, &exe));
    let Some(install) = install else {
        return off("Isonomic is not running from an installed copy");
    };
    let system = crate::problems::macos_version().and_then(|version| numbers(&version));
    let updater = Updater::new(
        config,
        Arc::new(updates::fetch::Http),
        install,
        current,
        Machine::this(system),
        &downloads,
    );
    match updater.run() {
        Ok(()) => Some(updater),
        Err(error) => off(&format!("no thread for them ({})", error.kind())),
    }
}

/// The click: replace the installed copy (`replace`) off the foreground
/// thread, then `quit`. A relaunch that fails is in the updater's state,
/// marked as the click's answer, which the shell shows and says; the
/// window goes on running, and the launch is not yet counted a good one.
/// While `pending` is set a click is already on its way, and another one
/// does nothing: a double click is one relaunch.
fn relaunch(
    replace: impl FnOnce() -> Result<(), String> + Send + 'static,
    guard: Arc<LaunchGuard>,
    quit: impl FnOnce(&mut App) + 'static,
    pending: Arc<AtomicBool>,
    cx: &mut App,
) {
    if pending.swap(true, Ordering::SeqCst) {
        return;
    }
    cx.spawn(async move |cx| {
        let replaced = cx.background_spawn(async move {
            // A relaunch is a clean quit, and a good launch: noted in a
            // file, so here and not on the foreground thread.
            replace().inspect(|()| guard.survived())
        });
        if replaced.await.is_ok() {
            cx.update(quit);
        } else {
            pending.store(false, Ordering::SeqCst);
        }
    })
    .detach();
}

/// Join an updater to the shell: a click on the button is `click`, and
/// the shell shows each state as it comes, for as long as both are there.
async fn join(
    mut states: States,
    click: impl Fn(&mut App) + 'static,
    shell: WeakEntity<Shell>,
    cx: &mut AsyncApp,
) {
    if shell
        .update(cx, |shell, cx| {
            shell.on_relaunch(click);
            shell.set_updates_on(true, cx);
        })
        .is_err()
    {
        return;
    }
    loop {
        let latest = status(&states.borrow_and_update());
        let shown = shell.update(cx, |shell, cx| shell.set_update(latest, cx));
        if shown.is_err() || states.changed().await.is_err() {
            break;
        }
    }
}

/// Start looking for updates, and show them in the shell's bar. `capsule`
/// is the Capsule's folder, where a download is kept until it is checked.
pub fn start(capsule: &Path, client: Client, guard: Arc<LaunchGuard>, cx: &mut Context<Shell>) {
    let downloads = capsule.join("updates");
    cx.spawn(async move |shell, cx| {
        // Reads the build's settings and may write the log: off the
        // foreground thread, like the rest of the start.
        let started = cx.background_spawn(async move { updater(Config::configured()?, downloads) });
        let Some(updater) = started.await else {
            return;
        };
        let states = updater.state();
        let pending = Arc::new(AtomicBool::new(false));
        let click = move |cx: &mut App| {
            let (updater, client) = (Arc::clone(&updater), client.clone());
            relaunch(
                // Stops the engine in order, as Quit does, and quits only
                // once it has: the new version must not meet it.
                move || updater.relaunch(std::process::id()),
                Arc::clone(&guard),
                move |cx| lifecycle::quit_once_stopped(client, cx),
                Arc::clone(&pending),
                cx,
            )
        };
        join(states, click, shell, cx).await;
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_follows_the_updater() {
        let state = |stage| State {
            stage,
            version: "0.9.1 (231)".into(),
            ..State::default()
        };
        assert_eq!(status(&State::default()), UpdateStatus::default());
        assert_eq!(status(&State::default()).label(), None);
        let downloading = status(&state(Stage::Downloading));
        assert_eq!(downloading.label(), Some("Update available"));
        assert_eq!(downloading.version, "0.9.1 (231)");
        assert_eq!(
            status(&state(Stage::Ready)).label(),
            Some("Relaunch to update")
        );
        assert_eq!(
            status(&state(Stage::Relaunching)).stage,
            UpdateStage::Relaunching
        );
        let failed = State {
            problem: Some("it broke".into()),
            problems: 2,
            failed_clicks: 1,
            ..State::default()
        };
        assert_eq!(status(&failed).problem.as_deref(), Some("it broke"));
        // The same words said again are told apart by their count.
        assert_eq!(status(&failed).problems, 2);
        // And one that answers a click by the count of failed clicks.
        assert_eq!(status(&failed).failed_clicks, 1);
    }
}

#[cfg(test)]
mod wiring;

#[cfg(all(test, feature = "test-sign-in"))]
#[test]
fn the_test_version_never_updates() {
    const { assert!(!UPDATES_ALLOWED) };
    let downloads = std::env::temp_dir().join("isonomic-test-version-updates");
    let config = Config {
        url: "https://updates.example/stable/updates.json".into(),
        key: updates::verify::PublicKey::from_hex(&"11".repeat(32)).unwrap(),
    };
    assert!(updater(config, downloads).is_none());
}
