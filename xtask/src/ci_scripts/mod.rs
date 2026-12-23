// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The release scripts in `packaging/ci`, run for real in a scratch folder:
//! against stand-in repositories for the checkouts, and against stand-in
//! commands for the tools a test machine does not have (the compiler, the
//! Mac's and Windows' signing tools, the storage step). Every
//! stand-in writes down the arguments it was given, so a test can say what
//! was never on a command line.

mod keychain;
mod package;
mod plan;
mod prepare;
mod store;
mod store_build;
mod store_fetch;
mod workflows;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::util;

/// A scratch folder, removed on drop.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "isonomic-ci-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        // Resolved, so that paths the scripts print compare equal.
        Self(dir.canonicalize().unwrap())
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }

    /// Write a file, making its folders.
    pub fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.path(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    pub fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.path(relative)).unwrap_or_default()
    }

    /// A stand-in command in `bin`, first on the scripts' path. It writes
    /// its name and arguments to the file `calls`, then runs `body` (sh).
    pub fn tool(&self, name: &str, body: &str) {
        use std::os::unix::fs::PermissionsExt as _;
        let path = self.write(
            &format!("bin/{name}"),
            &format!("#!/bin/sh\necho \"{name} $*\" >> \"$CALLS\"\n{body}\n"),
        );
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Every command line the stand-ins were given.
    pub fn calls(&self) -> String {
        self.read("calls")
    }

    /// A command with nothing of this machine's in its environment but the
    /// path, behind the stand-ins.
    pub fn command(&self, program: &str, dir: &Path) -> Command {
        let mut command = Command::new(program);
        let path = std::env::var("PATH").unwrap_or_default();
        command
            .current_dir(dir)
            .env_clear()
            .env("PATH", format!("{}:{path}", self.path("bin").display()))
            .env("HOME", &self.0)
            .env("TMPDIR", &self.0)
            .env("CALLS", self.path("calls"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@isonomic.com")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@isonomic.com");
        command
    }

    /// Run git in `dir`; its output, trimmed. Panics when git fails.
    pub fn git(&self, dir: &Path, args: &[&str]) -> String {
        let out = self.command("git", dir).args(args).output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?} in {}: {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// Commit everything in `dir` (made a repository first, when it is
    /// not one); the new commit.
    pub fn commit(&self, dir: &Path, message: &str) -> String {
        std::fs::create_dir_all(dir).unwrap();
        if !dir.join(".git").exists() {
            self.git(dir, &["init", "-q", "-b", "main"]);
        }
        self.git(dir, &["add", "-A"]);
        self.git(dir, &["commit", "-q", "--allow-empty", "-m", message]);
        self.git(dir, &["rev-parse", "HEAD"])
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// How a script ended.
pub struct Ran {
    pub ok: bool,
    /// Its output and its errors, together.
    pub text: String,
}

/// Run one of the scripts with bash, as the workflow does.
pub fn run(mut command: Command) -> Ran {
    let out = command.output().unwrap();
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Ran {
        ok: out.status.success(),
        text,
    }
}

/// A script in `packaging/ci`.
pub fn script(name: &str) -> PathBuf {
    util::desktop_root().join("packaging/ci").join(name)
}

/// A stand-in for this repository's root: the files the scripts read, and
/// the scripts themselves where the workflow finds them.
pub fn desktop(scratch: &Scratch, folder: &str) -> PathBuf {
    let root = scratch.path(folder);
    scratch.write(
        &format!("{folder}/Cargo.toml"),
        "[workspace.package]\nversion = \"0.9.0\"\n",
    );
    scratch.write(&format!("{folder}/LICENSE"), "the window's licence\n");
    scratch.write(&format!("{folder}/SDK_REF"), "none\n");
    root
}
