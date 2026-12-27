// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's link to the engine.
//!
//! One connection per process, on the socket the engine keeps for the
//! window. This crate works out where that is, starts the engine when nothing is listening there, and hands
//! out a client that reconnects on its own. It knows nothing about windows
//! or views: the shell receives a `Client` and a watch on the live status.
//!
//! The connection runs on a small Tokio runtime owned by the link. The
//! client's methods and its live watch can be awaited from the interface
//! framework's own executor.
//!
//! From an app bundle on macOS, the engine is started through the login
//! agent (`agent`), so the engine the window starts is one the agent
//! restarts after a crash.

pub mod agent;
pub mod older;
pub mod problems;
pub mod settings;
pub mod setup;
pub mod starts;
#[cfg(all(unix, feature = "test-sign-in"))]
pub mod test_version;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use agent::{in_app_bundle, LoginAgent, SystemLaunchctl};
use isonomic_client::{Client, Connector, Options};
use isonomic_proto::locate;
use older::Older;
use problems::Problems;
use starts::Starts;

/// Path of the engine binary, when it is not next to the window binary.
pub const ENV_ENGINE_BIN: &str = "ISONOMIC_ENGINE_BIN";
/// File name of the engine binary beside the window binary.
pub const ENGINE_BIN_NAME: &str = "isonomic-capsule";
/// The engine's own helper app, in the app's `Contents/Helpers`.
pub const ENGINE_APP: &str = "Isonomic Engine.app";

/// The engine for the window at `exe`: in the app's engine helper when the
/// window is in an app, otherwise beside it, where both were built.
fn engine_for(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    if !dir.ends_with("Contents/MacOS") {
        return Some(dir.join(ENGINE_BIN_NAME));
    }
    let helper = dir.parent()?.join("Helpers").join(ENGINE_APP);
    Some(helper.join("Contents/MacOS").join(ENGINE_BIN_NAME))
}
/// Do not try to start the engine more often than this.
pub const RELAUNCH_AFTER: Duration = Duration::from_secs(10);

/// Starts the engine. The real one spawns the binary; tests script it.
pub trait Launcher: Send + Sync + 'static {
    fn launch(&self) -> io::Result<()>;

    /// Tell the engine it started, if one still runs, to stop in order.
    /// For an engine that can't be asked over its socket yet.
    fn stop(&self) {}
}

impl<F: Fn() -> io::Result<()> + Send + Sync + 'static> Launcher for F {
    fn launch(&self) -> io::Result<()> {
        self()
    }
}

/// Launches the engine binary as its own process group, so it keeps running
/// when the window exits. Its environment is passed through unchanged: the
/// engine reads only its own `ISONOMIC_` variables and builds every child's
/// environment from an allow-list.
pub struct EngineBinary {
    pub path: PathBuf,
    /// Where its standard error goes (appended), so an engine that dies on
    /// start leaves its reason. `None` discards it.
    pub log: Option<PathBuf>,
    /// Told when the engine can't start or exits with a failure.
    pub problems: Problems,
    /// The processes started, each for as long as it runs: one that is slow
    /// to listen can have a second beside it.
    pub running: Arc<Mutex<Vec<u32>>>,
}

impl Launcher for EngineBinary {
    fn launch(&self) -> io::Result<()> {
        let mut command = std::process::Command::new(&self.path);
        let stderr = match &self.log {
            Some(log) => {
                if let Some(dir) = log.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                let file = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(log)?;
                std::process::Stdio::from(file)
            }
            None => std::process::Stdio::null(),
        };
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(stderr);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn().inspect_err(|error| {
            self.problems
                .report(problems::not_started(&self.path, error));
        })?;
        let id = child.id();
        self.running.lock().expect("engine process lock").push(id);
        // Reap it if it exits while the window is still alive, and say why
        // when it failed.
        let (problems, log) = (self.problems.clone(), self.log.clone());
        let running = Arc::clone(&self.running);
        std::thread::spawn(move || {
            let ended = child.wait();
            let mut running = running.lock().expect("engine process lock");
            running.retain(|&other| other != id);
            drop(running);
            if let Ok(status) = ended {
                if !status.success() {
                    problems.report(problems::exited(&status, log.as_deref()));
                }
            }
        });
        Ok(())
    }

    /// The engine takes the signal as a request to stop in order, also
    /// while it is still starting. Windows has no such signal: there an
    /// engine that does not answer yet is left.
    fn stop(&self) {
        #[cfg(unix)]
        for &id in self.running.lock().expect("engine process lock").iter() {
            // SAFETY: kill only sends a signal, to a child of this process.
            unsafe { libc::kill(id as libc::pid_t, libc::SIGTERM) };
        }
    }
}

/// Starts the engine through the login agent when it's installed, and
/// spawns the binary otherwise (agent off, or not loaded).
pub struct AgentFirst {
    pub agent: Arc<LoginAgent>,
    pub binary: EngineBinary,
}

impl Launcher for AgentFirst {
    fn launch(&self) -> io::Result<()> {
        match self.agent.kickstart() {
            Ok(true) => Ok(()),
            _ => self.binary.launch(),
        }
    }

    fn stop(&self) {
        // First what takes no time: the window may be gone before the other.
        self.binary.stop();
        if let Err(error) = self.agent.stop() {
            eprintln!("[isonomic-desktop] the engine's login agent: {error}");
        }
    }
}

/// How long an engine may take connections and answer none before it is
/// said, in waits before another start: a minute in the app.
const STARTS_WITHIN: u32 = 6;

/// Wrap a connector so that a failed attempt asks the launcher to start the
/// engine, at most once per `relaunch_after`. The attempt itself still
/// fails; the client's own reconnect loop picks the engine up once it
/// listens. An engine from before the window had its own socket, found on
/// `apps`, is asked to stop first, and nothing is started while it does.
pub fn launching_connector(
    inner: Connector,
    apps: Option<Connector>,
    launcher: Arc<dyn Launcher>,
    relaunch_after: Duration,
    problems: Problems,
) -> Connector {
    let last_launch: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    // Since when something on the apps' socket answers nobody.
    let silent: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    // Whether an engine started here has yet to answer the window.
    let started = Arc::new(AtomicBool::new(false));
    Arc::new(move || {
        let attempt = inner();
        let inner = Arc::clone(&inner);
        let launcher = Arc::clone(&launcher);
        let last_launch = Arc::clone(&last_launch);
        let started = Arc::clone(&started);
        let silent = Arc::clone(&silent);
        let problems = problems.clone();
        let apps = apps.clone();
        Box::pin(async move {
            let mut result = attempt.await;
            // An engine opens the apps' socket just before the window's, and
            // is not an older one for being seen in between.
            if let (Err(_), Some(apps)) = (&result, &apps) {
                if apps().await.is_ok() {
                    result = inner().await;
                }
            }
            if result.is_ok() {
                started.store(false, Ordering::SeqCst);
                *silent.lock().expect("silent lock") = None;
                problems.clear();
            } else {
                // One started from here is not stopped: a copy with an
                // engine older than its window would start and stop it for
                // ever. It is said instead.
                let older = match &apps {
                    Some(apps) if started.load(Ordering::SeqCst) => older::look(apps).await,
                    Some(apps) => older::stop(apps).await,
                    None => Older::Absent,
                };
                if older != Older::Silent {
                    *silent.lock().expect("silent lock") = None;
                }
                match older {
                    Older::Absent => {}
                    Older::Silent => {
                        // A first start takes a while to answer.
                        let mut silent = silent.lock().expect("silent lock");
                        let since = *silent.get_or_insert_with(Instant::now);
                        if since.elapsed() >= relaunch_after * STARTS_WITHIN {
                            problems.report(older::SILENT.to_owned());
                        }
                        return result;
                    }
                    Older::Stopping => return result,
                    Older::Running => {
                        problems.report(older::MISMATCHED.to_owned());
                        return result;
                    }
                    Older::Stuck => {
                        problems.report(older::STUCK.to_owned());
                        return result;
                    }
                }
                let mut last = last_launch.lock().expect("launch lock");
                let due = last
                    .map(|at| at.elapsed() >= relaunch_after)
                    .unwrap_or(true);
                if due {
                    *last = Some(Instant::now());
                    if launcher.launch().is_ok() {
                        started.store(true, Ordering::SeqCst);
                    }
                }
            }
            result
        })
    })
}

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error(
        "cannot locate the Capsule directory: set {} or HOME",
        locate::ENV_CAPSULE_DIR
    )]
    NoCapsuleDir,
    #[error("io error: {0}")]
    Io(#[from] io::Error),
}

/// Where the socket is and which binary to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkConfig {
    /// The Capsule directory.
    pub root: PathBuf,
    /// The window's own socket.
    pub socket: PathBuf,
    /// `None` means never start the engine, only connect to it.
    pub engine: Option<PathBuf>,
    /// `~/Library/LaunchAgents`, when there is a home directory.
    pub launch_agents: Option<PathBuf>,
    pub user_id: u32,
    pub client_name: String,
}

#[cfg(unix)]
fn user_id() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

#[cfg(not(unix))]
fn user_id() -> u32 {
    0
}

impl LinkConfig {
    /// Work the configuration out from plain inputs. Pure, so tests pass
    /// their own.
    pub fn resolve(
        capsule_override: Option<std::ffi::OsString>,
        home: Option<PathBuf>,
        engine_override: Option<PathBuf>,
        window_binary: Option<PathBuf>,
        user_id: u32,
    ) -> Result<Self, LinkError> {
        let root = locate::capsule_root(capsule_override.as_deref(), home.as_deref())
            .ok_or(LinkError::NoCapsuleDir)?;
        let beside_window = window_binary.and_then(|exe| engine_for(&exe));
        Ok(Self {
            socket: locate::window_socket(&root, user_id),
            root,
            engine: engine_override.or(beside_window),
            launch_agents: home.map(|home| home.join("Library/LaunchAgents")),
            user_id,
            client_name: "isonomic-desktop".to_string(),
        })
    }

    /// How to reach the engine's broker as the window: the window's Unix
    /// socket, or on Windows the named pipe the SDK names from the Capsule
    /// root.
    pub fn engine_connector(&self) -> Connector {
        #[cfg(unix)]
        {
            isonomic_client::unix_connector(self.socket.clone())
        }
        #[cfg(windows)]
        {
            isonomic_client::pipe_connector(locate::window_pipe(&self.root))
        }
    }

    /// The socket or pipe the engine keeps for apps, where an older engine
    /// takes the window's calls.
    pub fn apps_connector(&self) -> Connector {
        #[cfg(unix)]
        {
            isonomic_client::unix_connector(locate::engine_socket(&self.root, self.user_id))
        }
        #[cfg(windows)]
        {
            isonomic_client::pipe_connector(locate::engine_pipe(&self.root))
        }
    }

    /// The Capsule directory, for first-run setup.
    pub fn capsule(&self) -> setup::Capsule {
        setup::Capsule::new(self.root.clone())
    }

    /// The login agent, on macOS when the engine is inside an app bundle.
    pub fn login_agent(&self) -> Option<LoginAgent> {
        if !cfg!(target_os = "macos") {
            return None;
        }
        let engine = self.engine.clone().filter(|path| in_app_bundle(path))?;
        Some(LoginAgent::new(
            self.launch_agents.clone()?,
            self.root.clone(),
            engine,
            self.user_id,
            Arc::new(SystemLaunchctl),
        ))
    }

    /// The configuration for this process.
    pub fn from_environment() -> Result<Self, LinkError> {
        let config = Self::resolve(
            std::env::var_os(locate::ENV_CAPSULE_DIR),
            std::env::var_os("HOME").map(PathBuf::from),
            std::env::var_os(ENV_ENGINE_BIN).map(PathBuf::from),
            std::env::current_exe().ok(),
            user_id(),
        )?;
        Ok(Self {
            // The login agent has one name on a computer, and it is
            // Isonomic's: the test version installs none.
            launch_agents: config
                .launch_agents
                .filter(|_| !cfg!(feature = "test-sign-in")),
            ..config
        })
    }
}

/// Whether the window runs from a path macOS made up for an app that was
/// opened without being moved first (App Translocation): a quarantined,
/// unnotarized download opened from the disk image or Downloads. Its path
/// changes every launch, so nothing may point at it.
pub fn translocated(exe: &std::path::Path) -> bool {
    exe.components()
        .any(|part| part.as_os_str() == "AppTranslocation")
}

/// The running link. Keep it alive for as long as the window process lives.
pub struct EngineLink {
    client: Client,
    problems: Problems,
    /// `None` when the link never starts an engine.
    starts: Option<Arc<Starts>>,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Drop for EngineLink {
    fn drop(&mut self) {
        // Never block on shutdown: the link may be dropped from async code.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

impl EngineLink {
    /// Start connecting in the background and return at once. With a login
    /// agent, a missing engine is started through it.
    pub fn start(config: LinkConfig, agent: Option<Arc<LoginAgent>>) -> Result<Self, LinkError> {
        let problems = Problems::default();
        let mut connector = config.engine_connector();
        let apps = config.apps_connector();
        let mut starts = None;
        if let Some(path) = config.engine {
            let binary = EngineBinary {
                path,
                // The engine's own log is `logs/engine.log`, which it writes
                // once it has accepted the Capsule; before that it only has
                // standard error.
                log: Some(config.root.join("logs").join("engine.stderr")),
                problems: problems.clone(),
                running: Arc::default(),
            };
            let launcher: Arc<dyn Launcher> = match agent {
                Some(agent) => Arc::new(AgentFirst { agent, binary }),
                None => Arc::new(binary),
            };
            let launcher = Arc::new(Starts::new(launcher));
            starts = Some(Arc::clone(&launcher));
            connector = launching_connector(
                connector,
                Some(apps),
                launcher,
                RELAUNCH_AFTER,
                problems.clone(),
            );
        }
        let mut link = Self::with_connector(connector, Options::new(config.client_name))?;
        link.problems = problems;
        link.starts = starts;
        Ok(link)
    }

    /// Start with any connector. Tests pass the in-memory engine's.
    pub fn with_connector(connector: Connector, options: Options) -> Result<Self, LinkError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("engine-link")
            .enable_all()
            .build()?;
        let client = Client::start(runtime.handle(), connector, options);
        Ok(Self {
            client,
            problems: Problems::default(),
            starts: None,
            runtime: Some(runtime),
        })
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    /// Start no engine from now on: the window is quitting. Without this
    /// the engine that is asked to stop is taken for a missing one, and
    /// another is started.
    pub fn start_no_more(&self) {
        if let Some(starts) = &self.starts {
            starts.no_more();
        }
    }

    /// Start no engine from now on, and tell the one this link started to
    /// stop, for a quit that comes before it answers. Blocks: call it off
    /// the foreground thread.
    pub fn stop_started(&self) {
        if let Some(starts) = &self.starts {
            starts.stop_started();
        }
    }

    /// Why the engine can't be reached, in plain words; `None` once
    /// connected.
    pub fn problems(&self) -> tokio::sync::watch::Receiver<Option<String>> {
        self.problems.watch()
    }
}
