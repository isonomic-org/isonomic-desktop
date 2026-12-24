// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Processes as the system lists them: who started whom, and what one
//! holds.

use std::process::Command;
use std::time::Duration;

struct Process {
    id: u32,
    parent: u32,
    kilobytes: f64,
    /// Since the system started or so; tells a process from a later one
    /// with the same number.
    started: String,
    name: String,
}

fn asked(program: &str, with: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .env("LC_ALL", "C")
        .args(with)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.stdout.is_empty() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{program} said nothing: {why}"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn all() -> Result<Vec<Process>, String> {
    let list = asked("ps", &["-axo", "pid=,ppid=,rss=,lstart=,comm="])?;
    let one = |line: &str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        Some(Process {
            id: words.first()?.parse().ok()?,
            parent: words.get(1)?.parse().ok()?,
            kilobytes: words.get(2)?.parse().ok()?,
            started: words.get(3..8)?.join(" "),
            name: words.get(8..)?.join(" "),
        })
    };
    Ok(list.lines().filter_map(one).collect())
}

/// A process and everything it started, and what those started.
pub struct Family(Vec<Process>);

impl Family {
    pub fn of(id: u32) -> Result<Self, String> {
        let mut rest = all()?;
        let mut family = Vec::new();
        let mut parents = vec![id];
        while let Some(parent) = parents.pop() {
            let (theirs, others): (Vec<_>, Vec<_>) =
                rest.into_iter().partition(|one| one.parent == parent);
            rest = others;
            parents.extend(theirs.iter().map(|one| one.id));
            family.extend(theirs);
        }
        family.extend(rest.into_iter().filter(|one| one.id == id));
        Ok(Self(family))
    }

    pub fn still_running(&self) -> Result<Vec<String>, String> {
        let now = all()?;
        let same = |one: &&Process| {
            now.iter()
                .any(|now| now.id == one.id && now.started == one.started)
        };
        let left = self.0.iter().filter(same);
        Ok(left.map(|one| format!("{} {}", one.id, one.name)).collect())
    }
}

/// What a process holds, and what it started.
pub struct Holds {
    /// Its own memory in MB, and that of all it and its own started.
    pub memory: f64,
    pub theirs: f64,
    /// Its open files.
    pub files: usize,
    /// How many processes it and its own have started.
    pub started: usize,
}

pub fn holds(id: u32) -> Result<Holds, String> {
    let family = Family::of(id)?.0;
    let own = family.iter().find(|one| one.id == id);
    let own = own.ok_or("the app is not running")?;
    let files = match cfg!(target_os = "linux") {
        true => std::fs::read_dir(format!("/proc/{id}/fd"))
            .map_err(|e| e.to_string())?
            .count(),
        false => asked("lsof", &["-p", &id.to_string()])?.lines().count(),
    };
    let whole: f64 = family.iter().map(|one| one.kilobytes).sum();
    Ok(Holds {
        memory: own.kilobytes / 1024.,
        theirs: (whole - own.kilobytes) / 1024.,
        files,
        started: family.len() - 1,
    })
}

/// How long `id` has kept a core busy so far.
pub fn worked(id: u32) -> Result<Duration, String> {
    if cfg!(target_os = "linux") {
        // In hundredths of a second; `ps` counts whole ones here.
        let stat = std::fs::read_to_string(format!("/proc/{id}/stat"));
        let stat = stat.map_err(|e| e.to_string())?;
        // The name may hold spaces and ends with the last parenthesis.
        let after = stat.rsplit(')').next().unwrap_or_default();
        let ticks = after.split_whitespace().skip(11).take(2);
        let ticks: u64 = ticks.filter_map(|n| n.parse::<u64>().ok()).sum();
        return Ok(Duration::from_millis(ticks * 10));
    }
    // Minutes and seconds with hundredths, after hours if it has any.
    let time = asked("ps", &["-o", "time=", "-p", &id.to_string()])?;
    let mut parts = time.trim().split(':').map(str::parse::<f64>);
    let seconds = parts.try_fold(0., |sum, part| part.map(|part| sum * 60. + part));
    seconds
        .map(Duration::from_secs_f64)
        .map_err(|_| format!("ps says {time:?}"))
}
