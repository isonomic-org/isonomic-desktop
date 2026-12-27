// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Opening the new version once this one has gone.
//!
//! The window starts a small waiter, stops the engine in order as Quit
//! does, and quits once the engine has stopped. The waiter watches for
//! this process to end and only then opens the installed copy, so the new
//! window never meets the old engine on its way down, and two windows
//! never show.

use std::process::{Command, Stdio};

use crate::install::{Install, Os};

/// Wait for the process in `$0` to end, then become the command given.
const WAIT_THEN_RUN: &str = r#"while kill -0 "$0" 2>/dev/null; do sleep 0.2; done; exec "$@""#;

/// The system's own shell on Windows, under its `SystemRoot`, and by its
/// name alone when that is not known.
const WINDOWS_SHELL: &str = "System32\\WindowsPowerShell\\v1.0\\powershell.exe";
const WINDOWS_SHELL_NAME: &str = "powershell.exe";
/// Where the Windows waiter reads the path it opens.
const WINDOWS_OPEN: &str = "ISONOMIC_RELAUNCH_OPEN";

/// The waiter for `install`: it opens the installed copy once the process
/// `pid` has ended.
pub fn waiter(install: &Install, pid: u32) -> Command {
    let open = install.launch_path();
    let mut command = match install.os {
        Os::Mac | Os::Linux => {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", WAIT_THEN_RUN]).arg(pid.to_string());
            if install.os == Os::Mac {
                // The system's opener starts the app as a click would; `-n`
                // because the system may not yet have seen this one end.
                command.args(["/usr/bin/open", "-n"]);
            }
            command.arg(open);
            command
        }
        Os::Windows => {
            let shell = std::env::var_os("SystemRoot")
                .map(|root| std::path::PathBuf::from(root).join(WINDOWS_SHELL))
                .unwrap_or_else(|| WINDOWS_SHELL_NAME.into());
            // The path is never part of the script, whatever it holds: the
            // script reads it from its environment.
            let script = format!(
                "Wait-Process -Id {pid} -ErrorAction SilentlyContinue; \
                 Start-Process -FilePath $env:{WINDOWS_OPEN}"
            );
            let mut command = Command::new(shell);
            command.env(WINDOWS_OPEN, open);
            command.args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
            ]);
            command.arg(script);
            command
        }
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut command);
    command
}

/// The waiter must outlive the window that starts it.
#[cfg(unix)]
fn detach(command: &mut Command) {
    use std::os::unix::process::CommandExt as _;
    command.process_group(0);
}

#[cfg(windows)]
fn detach(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    // No console window, and its own process group.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(any(unix, windows)))]
fn detach(_: &mut Command) {}

/// Start the waiter for the process `pid`: the window's own.
pub fn start(install: &Install, pid: u32) -> Result<(), String> {
    waiter(install, pid)
        .spawn()
        .map(drop)
        .map_err(|error| format!("the new version could not be opened ({})", error.kind()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn words(command: &Command) -> Vec<String> {
        std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|word| word.to_string_lossy().to_string())
            .collect()
    }

    /// `dir` and `name` joined by the system the test runs on, as the
    /// app's own paths are.
    fn joined(dir: &str, name: &str) -> String {
        Path::new(dir).join(name).display().to_string()
    }

    fn installed(os: Os, exe: &str) -> Install {
        let exe = Path::new(exe);
        Install::at(os, exe.parent().unwrap(), exe.file_name().unwrap())
    }

    #[test]
    fn each_system_waits_for_the_window_then_opens_the_installed_copy() {
        let mac = Install::at(
            Os::Mac,
            Path::new("/Applications/Isonomic.app"),
            "isonomic-desktop".as_ref(),
        );
        let words_mac = words(&waiter(&mac, 41));
        assert_eq!(words_mac[..3], ["/bin/sh", "-c", WAIT_THEN_RUN]);
        assert_eq!(
            words_mac[3..],
            ["41", "/usr/bin/open", "-n", "/Applications/Isonomic.app"]
        );

        let linux = installed(Os::Linux, "/opt/isonomic/isonomic-desktop");
        assert_eq!(
            words(&waiter(&linux, 42))[3..],
            ["42".to_owned(), joined("/opt/isonomic", "isonomic-desktop")]
        );

        let windows = installed(Os::Windows, "C:/Users/o'neil/Isonomic/isonomic-desktop.exe");
        let words_windows = words(&waiter(&windows, 43));
        assert!(words_windows[0].ends_with(WINDOWS_SHELL_NAME));
        // The path, quotes and all, is in the environment and not in
        // the script.
        let waiter_windows = waiter(&windows, 43);
        assert_eq!(
            words_windows.last().unwrap(),
            "Wait-Process -Id 43 -ErrorAction SilentlyContinue; \
             Start-Process -FilePath $env:ISONOMIC_RELAUNCH_OPEN"
        );
        let open = waiter_windows
            .get_envs()
            .find(|(name, _)| *name == WINDOWS_OPEN)
            .and_then(|(_, value)| value);
        assert_eq!(
            open.unwrap().to_string_lossy(),
            joined("C:/Users/o'neil/Isonomic", "isonomic-desktop.exe")
        );
    }

    /// The new version must not open while the old window is still there.
    #[cfg(unix)]
    #[test]
    fn the_new_version_opens_only_after_the_old_window_has_ended() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("isonomic-desktop");
        let opened = dir.path().join("opened");
        let script = format!("#!/bin/sh\necho new > '{}'\n", opened.display());
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let install = Install::at(Os::Linux, dir.path(), program.file_name().unwrap());

        // The "old window": a process that ends when its input closes.
        let mut old = Command::new("/bin/sh")
            .args(["-c", "read line"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        start(&install, old.id()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(700));
        assert!(!opened.exists(), "opened while the old window was running");

        drop(old.stdin.take());
        old.wait().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !opened.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(std::fs::read_to_string(&opened).unwrap(), "new\n");
    }

    #[test]
    fn a_waiter_that_cannot_start_is_an_error_not_a_quit() {
        // Another system's waiter: its shell is not on this one.
        let install = installed(Os::Windows, "/opt/isonomic/isonomic-desktop.exe");
        if cfg!(unix) {
            assert!(start(&install, 1)
                .unwrap_err()
                .contains("could not be opened"));
        }
    }
}
