// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Works a running app from a test: starts its check build in a scratch
//! Capsule of its own, connects to its automation port, makes calls on it,
//! and ends it by the keys a person quits with, or as the system does. It knows the port's lines and
//! nothing of any one app, so every app's stories can use it.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Value};

const SOCKET: &str = "ISONOMIC_UI_AUTOMATION_SOCKET";
const LOG: &str = "ISONOMIC_UI_AUTOMATION_LOG";
/// How long an app may take from its start to an answering port.
const STARTS_IN: Duration = Duration::from_secs(60);
/// How long an app may take to end once it is asked to.
const ENDS_IN: Duration = Duration::from_secs(30);
/// The window's key for Quit: Cmd-Q on the Mac, Ctrl-Q elsewhere.
#[cfg(target_os = "macos")]
const QUIT: &str = "cmd-q";
#[cfg(not(target_os = "macos"))]
const QUIT: &str = "ctrl-q";
/// Between two looks at something outside the app.
const LOOK_AGAIN: Duration = Duration::from_millis(20);

/// The folder an app under test lives in: its Capsule, its port and what
/// it logged. Gone, with everything in it, once this is dropped.
pub struct Home {
    folder: tempfile::TempDir,
    more: Vec<(String, String)>,
}

impl Home {
    /// A new Capsule, marked as scratch, so the engine keeps its keys in
    /// memory; set up already, and with no login item.
    pub fn new() -> io::Result<Self> {
        // A socket's path is at most 99 bytes, and a Mac's own temporary
        // folder uses up most of them.
        let mut folder = tempfile::Builder::new();
        folder.prefix("app-");
        // The port opens only where nobody else can write, whatever the
        // person's own mask for new files lets through.
        #[cfg(unix)]
        folder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
        let folder = folder.tempdir_in("/tmp")?;
        let home = Self {
            folder,
            more: Vec::new(),
        };
        let settings = home.capsule().join("settings");
        std::fs::create_dir_all(&settings)?;
        let scratch = json!({"format": 1, "scratch": true});
        std::fs::write(home.capsule().join("capsule.json"), scratch.to_string())?;
        std::fs::write(settings.join("setup-done"), "")?;
        std::fs::write(settings.join("start-at-login-off"), "")?;
        Ok(home)
    }

    /// The same Capsule before anyone has set it up: the app opens on first
    /// use.
    pub fn not_set_up(self) -> io::Result<Self> {
        std::fs::remove_file(self.capsule().join("settings/setup-done"))?;
        Ok(self)
    }

    /// Start the app with `name` set to `value` as well.
    pub fn with(mut self, name: &str, value: &str) -> Self {
        self.more.push((name.into(), value.into()));
        self
    }

    pub fn capsule(&self) -> PathBuf {
        self.folder.path().join("Capsule")
    }

    /// Every call made on the port, a line each.
    pub fn port_log(&self) -> PathBuf {
        self.folder.path().join("port.jsonl")
    }

    /// What the app wrote to its standard output and error.
    pub fn output(&self) -> PathBuf {
        self.folder.path().join("output.txt")
    }

    /// Copy what tells why a story failed into `to`: the port's log, the
    /// app's output and the Capsule's logs.
    pub fn keep_logs(&self, to: &Path) -> io::Result<()> {
        std::fs::create_dir_all(to)?;
        for file in [self.port_log(), self.output()] {
            if let Some(name) = file.file_name().filter(|_| file.is_file()) {
                std::fs::copy(&file, to.join(name))?;
            }
        }
        for entry in std::fs::read_dir(self.capsule().join("logs"))
            .into_iter()
            .flatten()
            .flatten()
        {
            if entry.path().is_file() {
                std::fs::copy(entry.path(), to.join(entry.file_name()))?;
            }
        }
        Ok(())
    }
}

type Asks = Box<dyn Write + Send>;
type Answers = Box<dyn BufRead + Send>;

/// A running app and the connection to its port.
pub struct App {
    child: Child,
    socket: PathBuf,
    /// When the port that answers was opened.
    opened: Option<SystemTime>,
    asks: Asks,
    answers: Answers,
    /// From the start of the process to the port's first answer.
    pub started_in: Duration,
}

impl App {
    /// Start `program` in `home` and wait until its port answers.
    pub fn start(program: &Path, home: &Home) -> Result<Self, String> {
        Self::start_as(program, home, |_| Ok(()))
    }

    /// [`Self::start`] on a computer so busy that the app stands still for
    /// `held` as it starts: from when `begun`, a file it writes, is there.
    #[cfg(unix)]
    pub fn start_held(
        program: &Path,
        home: &Home,
        begun: &Path,
        held: Duration,
    ) -> Result<Self, String> {
        Self::start_as(program, home, |id| {
            let started = Instant::now();
            while !begun.exists() {
                if started.elapsed() > STARTS_IN {
                    return Err(format!("{} did not come", begun.display()));
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            signal("STOP", id)?;
            std::thread::sleep(held);
            signal("CONT", id)
        })
    }

    fn start_as(
        program: &Path,
        home: &Home,
        begins: impl FnOnce(u32) -> Result<(), String>,
    ) -> Result<Self, String> {
        let socket = home.folder.path().join("port.sock");
        let output = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(home.output())
            .map_err(|e| e.to_string())?;
        let errors = output.try_clone().map_err(|e| e.to_string())?;
        let started = Instant::now();
        let mut child = Command::new(program)
            .env("ISONOMIC_CAPSULE_DIR", home.capsule())
            .env("ISONOMIC_KEY_STORE", "memory")
            .env(SOCKET, &socket)
            .env(LOG, home.port_log())
            .envs(home.more.iter().cloned())
            .stdin(Stdio::null())
            .stdout(output)
            .stderr(errors)
            .spawn()
            .map_err(|e| format!("{}: {e}", program.display()))?;
        let begun = begins(child.id());
        let connected = begun.and_then(|()| connect(&mut child, &socket, started));
        let (asks, answers) = match connected {
            Ok(both) => both,
            Err(why) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(why);
            }
        };
        let mut app = Self {
            child,
            opened: opened(&socket),
            socket,
            asks,
            answers,
            started_in: Duration::ZERO,
        };
        app.call(&json!({"call": "hello"}))?;
        app.started_in = started.elapsed();
        Ok(app)
    }

    /// One call to the port: its result, or why it was refused.
    pub fn call(&mut self, request: &Value) -> Result<Value, String> {
        let gone = |e: io::Error| format!("the app does not answer: {e}");
        writeln!(self.asks, "{request}").map_err(gone)?;
        let mut line = String::new();
        if self.answers.read_line(&mut line).map_err(gone)? == 0 {
            return Err(match self.child.try_wait() {
                Ok(Some(status)) => format!("the app ended: {status}"),
                _ => "the app closed its port".into(),
            });
        }
        let mut answer: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        match answer["ok"].as_bool() {
            Some(true) => Ok(answer["result"].take()),
            _ => Err(answer["error"].as_str().unwrap_or("refused").to_string()),
        }
    }

    /// Wait until the window being driven has given way to the next one,
    /// which opens the port again, and drive that. First use ends so. The
    /// old window is not asked: a call it can no longer answer is left
    /// hanging.
    pub fn next_window(&mut self) -> Result<(), String> {
        let asked = Instant::now();
        while opened(&self.socket).is_none_or(|at| Some(at) == self.opened) {
            if asked.elapsed() > STARTS_IN {
                return Err("the window is still the same one".into());
            }
            std::thread::sleep(LOOK_AGAIN);
        }
        self.opened = opened(&self.socket);
        (self.asks, self.answers) = connect(&mut self.child, &self.socket, Instant::now())?;
        self.call(&json!({"call": "hello"})).map(drop)
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Ask the app to end by the keys a person quits with, and wait for it.
    pub fn quit(mut self) -> Result<ExitStatus, String> {
        self.end()
    }

    /// Have the system end the app, as the Dock's Quit and logging out do,
    /// and wait for it.
    #[cfg(target_os = "macos")]
    pub fn quit_by_system(mut self) -> Result<ExitStatus, String> {
        // The app's own window hears nothing of this beforehand.
        let ask = format!(
            "ObjC.import('AppKit'); \
             $.NSRunningApplication.runningApplicationWithProcessIdentifier({}).terminate",
            self.id()
        );
        let asked = Command::new("/usr/bin/osascript")
            .args(["-l", "JavaScript", "-e", &ask])
            .output()
            .map_err(|e| e.to_string())?;
        if String::from_utf8_lossy(&asked.stdout).trim() != "true" {
            return Err(format!("the system did not ask it to quit: {asked:?}"));
        }
        self.ended()
    }

    fn end(&mut self) -> Result<ExitStatus, String> {
        // The port closes with the app, so this may never be answered.
        let _ = self.call(&json!({"call": "key", "keys": QUIT}));
        self.ended()
    }

    fn ended(&mut self) -> Result<ExitStatus, String> {
        let asked = Instant::now();
        while asked.elapsed() < ENDS_IN {
            if let Some(status) = self.child.try_wait().map_err(|e| e.to_string())? {
                return Ok(status);
            }
            std::thread::sleep(LOOK_AGAIN);
        }
        Err(format!("it still runs {} s after Quit", ENDS_IN.as_secs()))
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // Asked first even when a story failed: an app that is killed
        // leaves its engine and the engine's services behind.
        let ended = matches!(self.child.try_wait(), Ok(Some(_))) || self.end().is_ok();
        if !ended {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(unix)]
fn signal(name: &str, id: u32) -> Result<(), String> {
    let sent = Command::new("kill")
        .args([format!("-{name}"), id.to_string()])
        .status();
    match sent {
        Ok(status) if status.success() => Ok(()),
        other => Err(format!("kill -{name} {id}: {other:?}")),
    }
}

fn opened(socket: &Path) -> Option<SystemTime> {
    std::fs::metadata(socket).and_then(|m| m.modified()).ok()
}

#[cfg(unix)]
fn open(socket: &Path) -> io::Result<(Asks, Answers)> {
    /// How long one call may take to be answered.
    const ANSWERS_IN: Duration = Duration::from_secs(60);
    let asks = std::os::unix::net::UnixStream::connect(socket)?;
    asks.set_read_timeout(Some(ANSWERS_IN))?;
    let answers = io::BufReader::new(asks.try_clone()?);
    Ok((Box::new(asks), Box::new(answers)))
}

/// The port has a Unix socket and nothing else yet.
#[cfg(not(unix))]
fn open(_: &Path) -> io::Result<(Asks, Answers)> {
    Err(io::ErrorKind::Unsupported.into())
}

fn connect(child: &mut Child, socket: &Path, started: Instant) -> Result<(Asks, Answers), String> {
    loop {
        match open(socket) {
            Ok(both) => return Ok(both),
            Err(e) if e.kind() == io::ErrorKind::Unsupported => {
                return Err("the automation port does not run on this system".into());
            }
            // Not there yet.
            Err(_) => {}
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Err(format!("the app ended before its port opened: {status}"));
        }
        if started.elapsed() > STARTS_IN {
            let seconds = STARTS_IN.as_secs();
            return Err(format!("no port {seconds} s after the start"));
        }
        std::thread::sleep(LOOK_AGAIN);
    }
}
