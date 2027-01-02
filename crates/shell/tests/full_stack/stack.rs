// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The real engine for the full-stack suites: where it is, a Capsule that
//! the suites share, starting and stopping it through the window's own
//! engine link, and the results file every suite appends to.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine_link::{EngineLink, LinkConfig};
use isonomic_client::{Client, Live};
use isonomic_proto::ServiceState;

/// The first start creates the database; later ones are quick.
const START: Duration = Duration::from_secs(120);

/// What the suites are run against, from `ISONOMIC_QA_*`.
pub struct Config {
    pub engine: PathBuf,
    pub bundle: PathBuf,
    /// Kept between suites, so onboarding's work is there for the rest.
    pub capsule: PathBuf,
    /// `results.jsonl` and the engine's logs are copied here.
    pub out: PathBuf,
    /// A suite stops starting new work after this long.
    pub budget: Duration,
}

impl Config {
    /// `None` (the suite is skipped) unless the engine and its services
    /// are named.
    pub fn from_env() -> Option<Config> {
        let engine = std::env::var_os("ISONOMIC_QA_ENGINE")?;
        let bundle = std::env::var_os("ISONOMIC_QA_BUNDLE")?;
        let out = std::env::var_os("ISONOMIC_QA_OUT")
            .map_or_else(|| std::env::temp_dir().join("isonomic-qa"), PathBuf::from);
        let capsule = std::env::var_os("ISONOMIC_QA_CAPSULE")
            .map_or_else(|| out.join("Capsule"), PathBuf::from);
        let budget = std::env::var("ISONOMIC_QA_BUDGET_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1500);
        std::fs::create_dir_all(&out).expect("the results folder");
        Some(Config {
            engine: engine.into(),
            bundle: bundle.into(),
            capsule,
            out,
            budget: Duration::from_secs(budget),
        })
    }

    pub fn results(&self) -> Results {
        Results {
            path: self.out.join("results.jsonl"),
        }
    }
}

/// One line per checked item: `{suite, item, verdict, detail, secs}`.
pub struct Results {
    path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail,
    /// Could not be run here: a missing account, disk or memory.
    Blocked,
}

impl Verdict {
    fn word(self) -> &'static str {
        match self {
            Verdict::Pass => "PASS",
            Verdict::Fail => "FAIL",
            Verdict::Blocked => "BLOCKED",
        }
    }
}

impl Results {
    pub fn record(&self, suite: &str, item: &str, verdict: Verdict, detail: &str, secs: f64) {
        let line = serde_json::json!({
            "suite": suite, "item": item, "verdict": verdict.word(),
            "detail": detail, "secs": (secs * 10.0).round() / 10.0,
        });
        eprintln!("[{}] {suite} / {item}: {detail}", verdict.word());
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .expect("the results file");
        writeln!(file, "{line}").expect("a result written");
    }

    /// Items of `suite` already given a verdict by an earlier run.
    pub fn done(&self, suite: &str) -> Vec<String> {
        let text = std::fs::read_to_string(&self.path).unwrap_or_default();
        text.lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter(|v| v["suite"] == suite)
            .filter_map(|v| v["item"].as_str().map(str::to_owned))
            .collect()
    }

    /// The failures of `suite` recorded after line `since`, for the
    /// test's own pass or fail.
    pub fn failed(&self, suite: &str, since: usize) -> Vec<String> {
        let text = std::fs::read_to_string(&self.path).unwrap_or_default();
        text.lines()
            .skip(since)
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter(|v| v["suite"] == suite && v["verdict"] == "FAIL")
            .map(|v| format!("{}: {}", v["item"], v["detail"]))
            .collect()
    }

    pub fn len(&self) -> usize {
        std::fs::read_to_string(&self.path)
            .unwrap_or_default()
            .lines()
            .count()
    }
}

/// The engine, started by the window's link on the shared Capsule.
pub struct Stack {
    pub runtime: tokio::runtime::Runtime,
    pub link: Option<EngineLink>,
    pub started: Duration,
}

impl Stack {
    pub fn start(config: &Config) -> Stack {
        scratch_marker(&config.capsule);
        // The engine the link starts inherits these. On Linux the ID's
        // keys are kept in memory, which only a scratch Capsule allows.
        std::env::set_var("ISONOMIC_CAPSULE_DIR", &config.capsule);
        std::env::set_var("ISONOMIC_BUNDLE_DIR", &config.bundle);
        if !cfg!(target_os = "macos") {
            std::env::set_var("ISONOMIC_KEY_STORE", "memory");
        }
        let link_config = LinkConfig::resolve(
            Some(config.capsule.clone().into()),
            None,
            Some(config.engine.clone()),
            None,
            user_id(),
        )
        .expect("the link's configuration");
        link_config.capsule().prepare().expect("the Capsule");
        let begun = Instant::now();
        let link = EngineLink::start(link_config, None).expect("the link starts");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            wait(link.client(), "the engine to answer", |live| live.connected).await;
            wait(link.client(), "the database", |live| {
                live.system.as_ref().is_some_and(|system| {
                    system
                        .services
                        .iter()
                        .any(|s| s.name == "postgres" && s.state == ServiceState::Healthy)
                })
            })
            .await;
        });
        Stack {
            runtime,
            link: Some(link),
            started: begun.elapsed(),
        }
    }

    pub fn client(&self) -> Client {
        self.link.as_ref().expect("running").client().clone()
    }

    /// Quit, as the menu's Quit does, and wait for the engine to go.
    pub fn stop(mut self) {
        let link = self.link.take().expect("running");
        self.runtime.block_on(async {
            let _ = link.client().shutdown().await;
            wait(link.client(), "the engine to stop", |live| !live.connected).await;
        });
        drop(link);
    }
}

impl Drop for Stack {
    /// A suite that panicked still stops its engine, and with it the
    /// services the engine started, so the next suite and the machine are
    /// left clean. Nothing here may panic: it can run while unwinding.
    fn drop(&mut self) {
        if let Some(link) = self.link.take() {
            self.runtime.block_on(async {
                let stopped = async {
                    let _ = link.client().shutdown().await;
                    let _ = link.client().live().wait_for(|live| !live.connected).await;
                };
                let _ = tokio::time::timeout(START, stopped).await;
            });
            drop(link);
        }
        let idle = tokio::runtime::Builder::new_current_thread().build();
        if let Ok(idle) = idle {
            std::mem::replace(&mut self.runtime, idle).shutdown_timeout(Duration::from_secs(5));
        }
    }
}

pub async fn wait(client: &Client, what: &str, done: impl FnMut(&Live) -> bool) {
    let mut live = client.live();
    tokio::time::timeout(START, live.wait_for(done))
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
        .expect("the client stopped");
}

/// A Capsule made for testing says so before the engine first opens it.
fn scratch_marker(capsule: &Path) {
    let marker = capsule.join("capsule.json");
    if !marker.exists() {
        std::fs::create_dir_all(capsule).expect("the Capsule folder");
        std::fs::write(&marker, "{\"format\": 1, \"scratch\": true}\n").expect("the marker");
    }
}

/// Free bytes on the disk that holds `path`.
pub fn free_bytes(path: &Path) -> u64 {
    let output = std::process::Command::new("df")
        .args(["-Pk"])
        .arg(path)
        .output()
        .expect("df runs");
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .nth(1)
        .and_then(|line| line.split_whitespace().nth(3))
        .and_then(|kb| kb.parse::<u64>().ok())
        .map_or(0, |kb| kb * 1024)
}

fn user_id() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}
