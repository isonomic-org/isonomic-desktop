// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's side of problem reports at startup: its log, the panic
//! hook, the hang watchdog and the crash-loop guard. Reports are kept in
//! the Capsule; nothing is sent from this build.

use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use reports::guard::{safe_start, LaunchGuard};
use reports::log::WindowLog;
use reports::panic::{AppCrate, Context};
use reports::store::Store;
use reports::watchdog::{self, Beat};
use reports::{Build, System};

/// The notice after a safe start: its title, then what it says.
pub const SAFE_TITLE: &str = "Isonomic opened without its apps";
pub const SAFE_NOTICE: &str = "Isonomic stopped as it started three times in a row, so it opened \
without its apps this time. Quit and open it again to bring them back.";

pub struct Problems {
    pub context: Arc<Context>,
    pub guard: LaunchGuard,
    /// Start with no app mounted.
    pub safe: bool,
    pub beat: Beat,
}

fn build() -> Build {
    Build {
        version: env!("CARGO_PKG_VERSION").into(),
        build: env!("ISONOMIC_REPORT_BUILD").into(),
        arch: std::env::consts::ARCH.into(),
        sdk: env!("ISONOMIC_REPORT_SDK").into(),
        chat: env!("ISONOMIC_REPORT_CHAT").into(),
        engine: env!("ISONOMIC_REPORT_ENGINE").into(),
    }
}

/// The system's version, from its own program. `None` where there is no
/// such program or it fails.
pub(crate) fn macos_version() -> Option<String> {
    Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|version| !version.is_empty())
}

/// Put the system's version into `context` once `read` has it, on a thread
/// of its own: `read` runs a program and waits for it, and the window must
/// not open later for that. A report written before it answers names the
/// system only.
fn version_later(
    context: &Arc<Context>,
    read: impl FnOnce() -> Option<String> + Send + 'static,
) -> Option<std::thread::JoinHandle<()>> {
    let context = Arc::clone(context);
    std::thread::Builder::new()
        .name("os-version".into())
        .spawn(move || {
            if let (Some(version), Ok(mut system)) = (read(), context.system.lock()) {
                system.os_version = version;
            }
        })
        .ok()
}

/// The Capsule's format number, from its `capsule.json`.
fn capsule_format(root: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(root.join("capsule.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value["format"].as_u64().map(|n| n as u32)
}

/// Before the window opens: count this launch, open the log, install the
/// hook and start the watchdog. Blocks briefly on the disk, never on a
/// program; call it before the event loop. A self-check never starts safe.
pub fn start(root: &Path, apps: Vec<AppCrate>, check: bool) -> Problems {
    WindowLog::in_capsule(root).install();
    let guard = LaunchGuard::in_capsule(root);
    let ended_early = guard.begin();
    let safe = !check && safe_start(ended_early);
    let store = Store::in_capsule(root);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    store.prune(now.as_millis());
    let context = Arc::new(Context {
        store,
        build: build(),
        system: Mutex::new(System {
            os_version: std::env::consts::OS.to_string(),
            capsule_format: capsule_format(root),
            ..System::default()
        }),
        home: std::env::var("HOME").ok(),
        apps,
        tab: Mutex::new(Some(shell::tabs::NO_TABS.into())),
        started: Instant::now(),
    });
    reports::panic::install(Arc::clone(&context));
    version_later(&context, macos_version);
    let beat = watchdog::start(Arc::clone(&context));
    if safe {
        reports::log::line(&format!(
            "safe start after {ended_early} early ends in a row"
        ));
    }
    Problems {
        context,
        guard,
        safe,
        beat,
    }
}

/// Record the machine's profile once the engine has said it.
pub fn profile_known(context: &Context, profile: &str, total_memory_bytes: u64) {
    if let Ok(mut system) = context.system.lock() {
        system.profile = Some(profile.to_string());
        system.memory_gb = Some((total_memory_bytes + (1 << 29)) >> 30);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_systems_version_arrives_later_and_nothing_waits_for_it() {
        let capsule = tempfile::tempdir().unwrap();
        let context = Arc::new(Context {
            store: Store::in_capsule(capsule.path()),
            build: Build::default(),
            system: Mutex::new(System {
                os_version: "macos".into(),
                ..System::default()
            }),
            home: None,
            apps: vec![],
            tab: Mutex::new(None),
            started: Instant::now(),
        });
        let version = |context: &Context| context.system.lock().unwrap().os_version.clone();

        // The program has not answered: the call is back, the name stands.
        let (answer, asked) = std::sync::mpsc::channel::<Option<String>>();
        let reading = version_later(&context, move || asked.recv().unwrap()).unwrap();
        assert_eq!(version(&context), "macos");
        answer.send(Some("15.1".into())).unwrap();
        reading.join().unwrap();
        assert_eq!(version(&context), "15.1");

        // A program that fails leaves what was there.
        version_later(&context, || None).unwrap().join().unwrap();
        assert_eq!(version(&context), "15.1");
    }
}
