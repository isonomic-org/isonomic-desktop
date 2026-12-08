// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! One real engine on a scratch Capsule, started the way the window starts
//! it (`engine_link::EngineLink`, because nothing listens), and a tally of
//! checks that prints one line per check.
//!
//! The engine inherits `ISONOMIC_CAPSULE_DIR`, `ISONOMIC_BUNDLE_DIR` and
//! `ISONOMIC_KEY_STORE` from this process, so only one rig runs at a time:
//! each takes the lock for its life.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use engine_link::{EngineLink, LinkConfig};
use isonomic_client::{Client, Live};
use isonomic_proto::ServiceState;

/// Generous: a first start makes the database.
pub const START: Duration = Duration::from_secs(120);
/// One call that should answer at once.
pub const CALL: Duration = Duration::from_secs(30);

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The engine and its services, from the environment; `None` skips.
pub fn programs() -> Option<(PathBuf, PathBuf)> {
    let engine = std::env::var_os("ISONOMIC_E2E_ENGINE").filter(|v| !v.is_empty())?;
    let bundle = std::env::var_os("ISONOMIC_E2E_BUNDLE").filter(|v| !v.is_empty())?;
    Some((engine.into(), bundle.into()))
}

/// The value of an `ISONOMIC_E2E_` variable, if set and not empty.
pub fn var(name: &str) -> Option<String> {
    std::env::var(format!("ISONOMIC_E2E_{name}"))
        .ok()
        .filter(|v| !v.trim().is_empty())
}

pub struct Rig {
    pub runtime: tokio::runtime::Runtime,
    pub capsule: PathBuf,
    pub engine: PathBuf,
    pub bundle: PathBuf,
    link: Option<EngineLink>,
    dir: tempfile::TempDir,
    _one: MutexGuard<'static, ()>,
}

impl Rig {
    /// A new scratch Capsule and its engine; `None` (and a line saying so)
    /// when the engine is not configured.
    pub fn start(feature: &str) -> Option<Rig> {
        let Some((engine, bundle)) = programs() else {
            eprintln!(
                "[{feature}] skipped: ISONOMIC_E2E_ENGINE and ISONOMIC_E2E_BUNDLE are not set"
            );
            return None;
        };
        let one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let capsule = scratch_capsule(dir.path(), "Capsule");
        let mut rig = Rig {
            runtime: tokio::runtime::Runtime::new().unwrap(),
            capsule,
            engine,
            bundle,
            link: None,
            dir,
            _one: one,
        };
        rig.connect();
        Some(rig)
    }

    /// Another scratch Capsule beside this one, for a second computer.
    pub fn sibling(&self, name: &str) -> PathBuf {
        scratch_capsule(self.capsule.parent().unwrap(), name)
    }

    /// Point the link (and the engine it starts) at `capsule`.
    pub fn switch_to(&mut self, capsule: PathBuf) {
        let left = self.quit();
        assert!(left.is_empty(), "the engine did not stop: {left:?}");
        self.capsule = capsule;
        self.connect();
    }

    /// Start a link to the rig's Capsule; the engine starts if nothing
    /// listens.
    pub fn connect(&mut self) {
        std::env::set_var("ISONOMIC_CAPSULE_DIR", &self.capsule);
        std::env::set_var("ISONOMIC_BUNDLE_DIR", &self.bundle);
        std::env::set_var("ISONOMIC_KEY_STORE", "memory");
        std::env::set_var(engine_link::ENV_ENGINE_BIN, &self.engine);
        let config = LinkConfig::from_environment().unwrap();
        config.capsule().prepare().unwrap();
        self.link = Some(EngineLink::start(config, None).unwrap());
    }

    pub fn link(&self) -> &EngineLink {
        self.link.as_ref().expect("the rig is connected")
    }

    pub fn client(&self) -> Client {
        self.link().client().clone()
    }

    pub fn block_on<T>(&self, work: impl Future<Output = T>) -> T {
        self.runtime.block_on(work)
    }

    /// Run one engine call, giving up after [`CALL`] so that a hung engine
    /// fails the test (and the rig's drop stops it) instead of hanging it.
    #[track_caller]
    pub fn call<T>(&self, work: impl Future<Output = T>) -> T {
        let at = std::panic::Location::caller();
        self.runtime.block_on(async {
            tokio::time::timeout(CALL, work)
                .await
                .unwrap_or_else(|_| panic!("timed out after {CALL:?}: the call at {at}"))
        })
    }

    /// Wait until the live status satisfies `done`.
    pub fn wait(&self, what: &str, limit: Duration, done: impl FnMut(&Live) -> bool) -> Duration {
        let started = Instant::now();
        let mut live = self.client().live();
        let waited = self.block_on(async {
            tokio::time::timeout(limit, live.wait_for(done))
                .await
                .is_ok()
        });
        if !waited {
            let problem = self.link().problems().borrow().clone();
            panic!("timed out after {limit:?} waiting for {what}; the link says: {problem:?}");
        }
        started.elapsed()
    }

    /// Wait until every core service the engine lists is healthy.
    pub fn healthy(&self) -> Duration {
        self.wait("every service healthy", START, |live| {
            live.connected
                && live.system.as_ref().is_some_and(|system| {
                    !system.services.is_empty()
                        && system
                            .services
                            .iter()
                            .all(|s| s.state == ServiceState::Healthy)
                })
        })
    }

    /// Quit as the window does: the engine stops every service in order,
    /// the link sees it gone, and nothing it started is left.
    pub fn quit(&mut self) -> Vec<u32> {
        let Some(link) = self.link.take() else {
            return Vec::new();
        };
        let client = link.client().clone();
        let mut live = client.live();
        if live.borrow().connected {
            self.runtime.block_on(async {
                let _ = tokio::time::timeout(CALL, client.shutdown()).await;
                let _ = tokio::time::timeout(START, live.wait_for(|l| !l.connected)).await;
            });
        }
        drop(link);
        settle(|| self.leftovers().is_empty(), Duration::from_secs(20));
        self.leftovers()
    }

    /// The engine process serving this Capsule, where the system lets us
    /// find it.
    pub fn engine_pid(&self) -> Option<u32> {
        let engine = std::fs::canonicalize(&self.engine).ok()?;
        procs()
            .into_iter()
            .find(|p| {
                std::fs::canonicalize(format!("/proc/{}/exe", p.pid)).ok() == Some(engine.clone())
                    && p.environ
                        .contains(&format!("ISONOMIC_CAPSULE_DIR={}", self.capsule.display()))
            })
            .map(|p| p.pid)
    }

    /// Processes still running for this rig's Capsules: an engine, or a
    /// service that names its scratch folder in its command line or
    /// environment.
    pub fn leftovers(&self) -> Vec<u32> {
        let capsule = self.dir.path().display().to_string();
        let me = std::process::id();
        procs()
            .into_iter()
            .filter(|p| {
                p.pid != me && (p.cmdline.contains(&capsule) || p.environ.contains(&capsule))
            })
            .map(|p| p.pid)
            .collect()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let left = self.quit();
        if let Some(dir) = var("LOGS") {
            keep_logs(&self.capsule, Path::new(&dir));
        }
        for pid in left {
            let _ = std::process::Command::new("kill")
                .args(["-9", &pid.to_string()])
                .status();
        }
    }
}

/// Copy a Capsule's logs to `dir`, for a report: `ISONOMIC_E2E_LOGS`.
fn keep_logs(capsule: &Path, dir: &Path) {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    let name = capsule
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Capsule");
    let into = dir.join(format!("{name}-{stamp}"));
    let Ok(files) = std::fs::read_dir(capsule.join("logs")) else {
        return;
    };
    let _ = std::fs::create_dir_all(&into);
    for file in files.flatten() {
        let _ = std::fs::copy(file.path(), into.join(file.file_name()));
    }
    eprintln!("logs kept in {}", into.display());
}

/// A Capsule directory marked as scratch, so the engine keeps the ID's keys
/// in memory and never in the system's key store.
fn scratch_capsule(parent: &Path, name: &str) -> PathBuf {
    let capsule = parent.join(name);
    std::fs::create_dir_all(&capsule).unwrap();
    std::fs::write(
        capsule.join("capsule.json"),
        "{\"format\": 1, \"scratch\": true}\n",
    )
    .unwrap();
    capsule
}

/// Poll a cheap local condition (the process table) until it holds.
pub fn settle(mut done: impl FnMut() -> bool, limit: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    done()
}

struct Proc {
    pid: u32,
    cmdline: String,
    environ: String,
}

/// The process table, where it can be read (`/proc`); empty elsewhere, so
/// the checks that need it say they were not run.
fn procs() -> Vec<Proc> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let read = |pid: u32, file: &str| {
        std::fs::read(format!("/proc/{pid}/{file}"))
            .map(|bytes| String::from_utf8_lossy(&bytes).replace('\0', " "))
            .unwrap_or_default()
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .map(|pid| Proc {
            pid,
            cmdline: read(pid, "cmdline"),
            environ: read(pid, "environ"),
        })
        .collect()
}

/// Whether the process table can be read here.
pub fn can_see_processes() -> bool {
    Path::new("/proc/self/environ").exists()
}

/// Run `work`, giving up after `limit`.
pub async fn within<T>(limit: Duration, what: &str, work: impl Future<Output = T>) -> T {
    tokio::time::timeout(limit, work)
        .await
        .unwrap_or_else(|_| panic!("timed out after {limit:?}: {what}"))
}

/// The checks of one feature: each prints `[feature] check: RESULT`, and
/// `finish` fails the test when any check failed. A known failure (an open
/// issue) prints KNOWN and fails only with `ISONOMIC_E2E_STRICT=1`.
pub struct Tally {
    feature: &'static str,
    failed: Vec<String>,
    strict: bool,
}

impl Tally {
    pub fn new(feature: &'static str) -> Self {
        Self {
            feature,
            failed: Vec::new(),
            strict: var("STRICT").is_some_and(|v| v == "1"),
        }
    }

    fn line(&self, check: &str, result: &str, detail: &str) {
        let detail = if detail.is_empty() {
            String::new()
        } else {
            format!(" ({detail})")
        };
        eprintln!("[{}] {check}: {result}{detail}", self.feature);
    }

    /// One check: PASS when `ok`, FAIL otherwise.
    pub fn check(&mut self, check: &str, ok: bool, detail: impl AsRef<str>) -> bool {
        let detail = detail.as_ref();
        if ok {
            self.line(check, "PASS", detail);
        } else {
            self.line(check, "FAIL", detail);
            self.failed.push(format!("{check}: {detail}"));
        }
        ok
    }

    /// A check with an open issue: KNOWN while it fails; PASS, with a note
    /// that the issue may be fixed, once it passes.
    pub fn known(&mut self, check: &str, issue: &str, ok: bool, detail: impl AsRef<str>) {
        let detail = detail.as_ref();
        if ok {
            self.line(check, "PASS", &format!("{issue} looks fixed; {detail}"));
        } else if self.strict {
            self.check(check, false, format!("{issue}; {detail}"));
        } else {
            self.line(check, "KNOWN", &format!("{issue}; {detail}"));
        }
    }

    pub fn skip(&self, check: &str, why: &str) {
        self.line(check, "SKIP", why);
    }

    pub fn finish(self) {
        assert!(
            self.failed.is_empty(),
            "[{}] {} failed:\n  {}",
            self.feature,
            self.failed.len(),
            self.failed.join("\n  ")
        );
    }
}
