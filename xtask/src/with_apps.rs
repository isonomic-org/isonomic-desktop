// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `cargo xtask with-apps`: this window with apps from other repositories.
//!
//! An app lives in its own repository. A list outside this one names each
//! app's repository and the commit to build; the step checks them out beside
//! a clone of this repository in a folder of its own, writes the clone's
//! `crates/more-apps` from the list, and builds the release there. No app's
//! code is copied anywhere, and nothing here says which apps there are:
//!
//! - the list and the work folder must be outside this checkout;
//! - the clone cannot be pushed;
//! - the step refuses to run in a workflow, whose logs and downloads anyone
//!   can read here.
//!
//! A checkout in the work folder with somebody's work in it is left alone:
//! the step stops and says so.
//!
//! Git fetches with whatever access the person already has. The list
//! ([`added_apps`](crate::added_apps) has its form) may have a lock file
//! beside it, the same name with `.lock`: the versions of what the apps
//! need. It is made when it is missing or no longer fits, always from this
//! repository's own, so nothing the window pins moves.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::added_apps;
use crate::util::{cargo, desktop_root, output, run, run_quiet};

const HOME: &str = "https://github.com/isonomic-org";
/// Marks a work folder as this step's own and, in a checkout's `.git`,
/// holds the commit the step left it at.
const MARK: &str = ".isonomic-with-apps";
const MORE_APPS: &str = "crates/more-apps";
/// What the step changes in its clone of this repository.
const WRITTEN: [&str; 4] = [
    "Cargo.lock",
    "crates/more-apps/Cargo.toml",
    "crates/more-apps/src/lib.rs",
    "crates/more-apps/usage.txt",
];
/// The pins an app shares with the window.
const PINS: [&str; 3] = ["SDK_REF", "UI_REF", "CHAT_REF"];

pub struct Options {
    list: PathBuf,
    work: PathBuf,
    prepare: bool,
    sign: bool,
    test_version: bool,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let (flags, paths): (Vec<_>, Vec<_>) = args.iter().partition(|a| a.starts_with("--"));
        let [list, work] = paths[..] else {
            return Err("with-apps takes the list and a work folder".into());
        };
        let mut options = Self {
            list: list.into(),
            work: work.into(),
            prepare: false,
            sign: false,
            test_version: false,
        };
        for flag in flags {
            match flag.as_str() {
                "--prepare" => options.prepare = true,
                "--sign" => options.sign = true,
                "--test-version" => options.test_version = true,
                _ => return Err(format!("with-apps does not know {flag}")),
            }
        }
        if options.prepare && options.sign {
            return Err("--prepare builds nothing, so there is nothing to sign".into());
        }
        Ok(options)
    }
}

pub fn build(options: &Options) -> Result<(), String> {
    if std::env::var_os("GITHUB_ACTIONS").is_some_and(|v| !v.is_empty()) {
        return Err(
            "with-apps does not run in a workflow: its log and downloads are public".into(),
        );
    }
    let here = canonical(&desktop_root())?;
    let list = outside(&here, &canonical(&options.list)?)?;
    if list
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lock"))
    {
        return Err("the list is named .lock, the name of the file made beside it".into());
    }
    let text = std::fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?;
    let apps = added_apps::parse(&text)?;
    let work = work_folder(&here, &options.work)?;

    let desktop = work.join("isonomic-desktop");
    clone_this(&here, &desktop)?;
    run(
        Command::new("packaging/ci/prepare.sh")
            .arg("--engine")
            .current_dir(&desktop),
        "packaging/ci/prepare.sh",
    )?;
    for app in &apps {
        let folder = work.join(&app.repository);
        fetch(
            &folder,
            &format!("{HOME}/{}.git", app.repository),
            &app.commit,
        )?;
        println!("{} at {:.12}", app.repository, app.commit);
        for pin in PINS {
            if let Some(other) = other_pin(&desktop, &folder, pin) {
                println!("  it was tested with {pin} {other:.12}; this build has the window's");
            }
        }
    }
    added_apps::write(&apps, &work, &desktop.join(MORE_APPS))?;
    fit_lock(&desktop, &list.with_extension("lock"))?;
    if options.prepare {
        println!("ready in {}", desktop.display());
        return Ok(());
    }
    let mut release = cargo(&desktop);
    // One shared with this checkout could run this checkout's xtask there.
    release.env_remove("CARGO_TARGET_DIR");
    release.args(["xtask", "release"]);
    if options.sign {
        release.arg("--sign");
    }
    if options.test_version {
        release.arg("--test-version");
    }
    run(&mut release, "cargo xtask release")
}

fn canonical(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// `path`, unless it is in this checkout, where it could be committed.
fn outside(here: &Path, path: &Path) -> Result<PathBuf, String> {
    if path.starts_with(here) {
        return Err(format!(
            "{} is in this repository, which is public: keep it elsewhere",
            path.display()
        ));
    }
    Ok(path.to_path_buf())
}

/// The work folder: new, empty, or one this step made.
fn work_folder(here: &Path, work: &Path) -> Result<PathBuf, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", work.display());
    // Where it really is, `..` and links followed, before anything is made.
    let real = match (work.exists(), work.file_name()) {
        (false, Some(name)) => {
            let parent = work.parent().filter(|p| !p.as_os_str().is_empty());
            canonical(parent.unwrap_or(Path::new(".")))?.join(name)
        }
        _ => canonical(work)?,
    };
    let work = outside(here, &real)?;
    if !work.exists() {
        std::fs::create_dir(&work).map_err(failed)?;
    }
    let mark = work.join(MARK);
    if !mark.exists() && std::fs::read_dir(&work).map_err(failed)?.next().is_some() {
        return Err(format!(
            "{} is not empty and not a folder this step made",
            work.display()
        ));
    }
    std::fs::write(&mark, "").map_err(failed)?;
    Ok(work)
}

fn git(folder: &Path, args: &[&str]) -> Result<(), String> {
    let what = format!("git {} in {}", args[0], folder.display());
    run_quiet(Command::new("git").args(args).current_dir(folder), &what)
}

/// `Ok` when `folder` is not there yet, or is a checkout this step made
/// that nobody has worked in since; `written` is what the step itself wrote.
fn ours(folder: &Path, written: &[&str]) -> Result<(), String> {
    let refuse = |why: &str| {
        let folder = folder.display();
        Err(format!(
            "{folder} {why}: move it away. Nothing was changed."
        ))
    };
    if folder.is_symlink() {
        return refuse("is a link, not a checkout this step made");
    }
    if !folder.exists() {
        return Ok(());
    }
    let Ok(left_at) = std::fs::read_to_string(folder.join(".git").join(MARK)) else {
        return refuse("is not a checkout this step made");
    };
    // Empty when the first fetch failed: there was no commit yet.
    let head = output(
        "git",
        &["rev-parse", "-q", "--verify", "HEAD"],
        Some(folder),
    );
    if head.unwrap_or_default() != left_at.trim() {
        return refuse("is at another commit than this step left it at");
    }
    let not_written: Vec<String> = written.iter().map(|p| format!(":(exclude){p}")).collect();
    // The Finder leaves .DS_Store where a person has only looked.
    let finder = ":(exclude,glob)**/.DS_Store";
    let mut args = vec!["status", "--porcelain", "--", ".", finder];
    args.extend(not_written.iter().map(String::as_str));
    match output("git", &args, Some(folder)) {
        Some(changes) if changes.is_empty() => Ok(()),
        _ => refuse("has changes of somebody's in it"),
    }
}

fn mark(folder: &Path, commit: &str) -> Result<(), String> {
    let mark = folder.join(".git").join(MARK);
    std::fs::write(&mark, commit).map_err(|e| format!("{}: {e}", mark.display()))
}

/// This repository at its commit, with its whole history: the build number
/// is the count of commits. What the last run wrote there is put back.
fn clone_this(here: &Path, desktop: &Path) -> Result<(), String> {
    ours(desktop, &WRITTEN)?;
    let head = output("git", &["rev-parse", "HEAD"], Some(here))
        .ok_or("this repository is not a git checkout")?;
    if output("git", &["status", "--porcelain"], Some(here)).is_some_and(|s| !s.is_empty()) {
        println!("what is not committed here is not in the build");
    }
    let from = here.to_str().ok_or("this folder's path is not text")?;
    if !desktop.exists() {
        let to = desktop
            .to_str()
            .ok_or("the work folder's path is not text")?;
        git(here, &["clone", "-q", from, to])?;
    }
    // Private code is built in it, so it must never be pushed.
    git(
        desktop,
        &["remote", "set-url", "--push", "origin", "no-push"],
    )?;
    git(desktop, &["fetch", "-q", from, "HEAD"])?;
    git(desktop, &["checkout", "-q", "--force", "--detach", &head])?;
    git(desktop, &["clean", "-q", "-f", "--", WRITTEN[3]])?;
    mark(desktop, &head)
}

/// The app at `commit`, in a checkout of this step's own.
fn fetch(folder: &Path, from: &str, commit: &str) -> Result<(), String> {
    ours(folder, &[])?;
    if !folder.exists() {
        std::fs::create_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        git(folder, &["init", "-q"])?;
        mark(folder, "")?;
    }
    if std::fs::read_to_string(folder.join(".git").join(MARK)).is_ok_and(|at| at == commit) {
        return Ok(());
    }
    git(folder, &["fetch", "-q", "--depth", "1", from, commit])?;
    git(folder, &["checkout", "-q", "--detach", commit])?;
    mark(folder, commit)
}

/// The app's own pin, where it has one and it is not the window's.
fn other_pin(desktop: &Path, app: &Path, pin: &str) -> Option<String> {
    let read = |folder: &Path| std::fs::read_to_string(folder.join(pin)).ok();
    let (ours, theirs) = (read(desktop)?, read(app)?);
    (ours.trim() != theirs.trim()).then(|| theirs.trim().to_string())
}

/// Give the clone the lock file kept beside the list, or make that file.
fn fit_lock(desktop: &Path, kept: &Path) -> Result<(), String> {
    let lock = desktop.join("Cargo.lock");
    let failed = |e: std::io::Error| format!("{}: {e}", kept.display());
    let ours = std::fs::read_to_string(&lock).map_err(failed)?;
    let metadata = |locked: &[&str]| {
        let mut metadata = cargo(desktop);
        metadata.args(["metadata", "--format-version", "1"]);
        run_quiet(metadata.args(locked), "cargo metadata")
    };
    if let Ok(text) = std::fs::read_to_string(kept) {
        if packages(&ours).is_subset(&packages(&text)) {
            std::fs::write(&lock, &text).map_err(failed)?;
            if metadata(&["--locked"]).is_ok() {
                return one_of_each(&text);
            }
            std::fs::write(&lock, &ours).map_err(failed)?;
        }
    }
    metadata(&[])?;
    let made = std::fs::read_to_string(&lock).map_err(failed)?;
    if !packages(&ours).is_subset(&packages(&made)) {
        return Err("the apps would move a version the window pins".into());
    }
    one_of_each(&made)?;
    std::fs::write(kept, made).map_err(failed)?;
    println!("new lock file: {}", kept.display());
    Ok(())
}

/// Our own libraries register actions by name, and the window ends as it
/// starts when one is registered twice: each may be in a build only once.
fn one_of_each(lock: &str) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for package in packages(lock).iter().filter(|p| p.contains(HOME)) {
        let name = package.split('"').nth(1).unwrap_or_default();
        // The repository without its tag: two of them may each have a "ui".
        let from = package.split_once(HOME).map(|(_, rest)| rest);
        let from = from.and_then(|rest| rest.split(['?', '#']).next());
        if !seen.insert((name.to_string(), from.map(str::to_string))) {
            return Err(format!(
                "two versions of {name} would be in the build, and the window could not start: \
                 whoever names the older one must move"
            ));
        }
    }
    Ok(())
}

/// Each package of a lock file, as its name, version and source.
fn packages(lock: &str) -> BTreeSet<String> {
    lock.split("[[package]]")
        .skip(1)
        .map(|package| {
            let named = ["name = ", "version = ", "source = "];
            let lines = package.lines();
            let kept = lines.filter(|line| named.iter().any(|name| line.starts_with(name)));
            kept.collect::<Vec<_>>().join(" ")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(args: &[&str]) -> Result<Options, String> {
        Options::parse(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn the_list_and_a_work_folder_are_asked_for() {
        assert!(args(&["apps.json", "/w", "--prepare"]).unwrap().prepare);
        assert!(args(&["apps.json", "/w", "--sign"]).unwrap().sign);
        let test = args(&["apps.json", "/w", "--test-version"]).unwrap();
        assert!(test.test_version && !args(&["apps.json", "/w"]).unwrap().test_version);
        assert!(args(&["apps.json"]).is_err());
        assert!(args(&["apps.json", "/w", "--upload"]).is_err());
        assert!(args(&["apps.json", "/w", "--sign", "--prepare"]).is_err());
    }

    #[test]
    fn nothing_of_the_apps_is_kept_in_this_repository() {
        let here = tempfile::tempdir().unwrap();
        let here = here.path().canonicalize().unwrap();
        assert!(outside(&here, &here.join("apps.json")).is_err());
        assert!(work_folder(&here, &here.join("build")).is_err());
        assert!(!here.join("build").exists());
        // Beside it, by the way a person in it would write that.
        let beside = tempfile::tempdir().unwrap();
        let repository = beside.path().canonicalize().unwrap().join("here");
        std::fs::create_dir(&repository).unwrap();
        let work = work_folder(&repository, &repository.join("../work")).unwrap();
        assert_eq!(work, repository.with_file_name("work"));
    }

    #[test]
    fn a_folder_with_something_in_it_is_left_alone() {
        let parent = tempfile::tempdir().unwrap();
        let here = Path::new("/not/here");
        let work = parent.path().join("work");
        work_folder(here, &work).unwrap();
        std::fs::write(work.join("built"), "").unwrap();
        work_folder(here, &work).unwrap();
        let other = parent.path().join("other");
        std::fs::create_dir(&other).unwrap();
        std::fs::write(other.join("mine"), "").unwrap();
        assert!(work_folder(here, &other).is_err());
        assert!(!other.join(MARK).exists());
    }

    /// A repository with one file at two commits.
    fn repository(folder: &Path) -> [String; 2] {
        std::fs::create_dir_all(folder.join(MORE_APPS)).unwrap();
        git(folder, &["init", "-q"]).unwrap();
        ["one", "two"].map(|text| {
            std::fs::write(folder.join(MORE_APPS).join("file"), text).unwrap();
            std::fs::write(folder.join("Cargo.lock"), text).unwrap();
            git(folder, &["add", "-A"]).unwrap();
            let who = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
            let commit = ["commit", "-q", "--no-gpg-sign", "-m", text];
            git(folder, &[&who[..], &commit[..]].concat()).unwrap();
            output("git", &["rev-parse", "HEAD"], Some(folder)).unwrap()
        })
    }

    #[test]
    fn an_app_is_checked_out_at_the_commit_named() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("from");
        let [one, two] = repository(&from);
        let app = dir.path().join("app");
        let file = || std::fs::read_to_string(app.join(MORE_APPS).join("file")).unwrap();
        for (commit, text) in [(&one, "one"), (&two, "two"), (&two, "two")] {
            fetch(&app, from.to_str().unwrap(), commit).unwrap();
            assert_eq!(file(), text);
        }
        let none = "0".repeat(40);
        assert!(fetch(&app, from.to_str().unwrap(), &none).is_err());
        // The first fetch failing leaves a folder the next run can use.
        let late = dir.path().join("late");
        assert!(fetch(&late, from.to_str().unwrap(), &none).is_err());
        fetch(&late, from.to_str().unwrap(), &one).unwrap();
    }

    #[test]
    fn somebodys_work_in_a_checkout_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("from");
        let [one, two] = repository(&from);
        let app = dir.path().join("app");
        let to_two = || fetch(&app, from.to_str().unwrap(), &two);
        fetch(&app, from.to_str().unwrap(), &one).unwrap();
        // Looked at in the Finder; then a new file, and a commit of theirs.
        std::fs::write(app.join(MORE_APPS).join(".DS_Store"), "").unwrap();
        ours(&app, &[]).unwrap();
        std::fs::write(app.join("mine"), "").unwrap();
        assert!(to_two().is_err());
        assert!(app.join("mine").exists());
        let who = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        git(&app, &["add", "-A"]).unwrap();
        let commit = ["commit", "-q", "--no-gpg-sign", "-m", "mine"];
        git(&app, &[&who[..], &commit[..]].concat()).unwrap();
        assert!(to_two().is_err());
        // A checkout this step did not make.
        assert!(fetch(&from, from.to_str().unwrap(), &one).is_err());
        assert!(clone_this(&from, &app).is_err());
    }

    #[test]
    fn the_clone_is_this_commit_and_cannot_be_pushed() {
        let dir = tempfile::tempdir().unwrap();
        let (here, desktop) = (dir.path().join("here"), dir.path().join("clone"));
        let [_, two] = repository(&here);
        clone_this(&here, &desktop).unwrap();
        std::fs::write(desktop.join("Cargo.lock"), "private").unwrap();
        std::fs::write(desktop.join(WRITTEN[3]), "private").unwrap();
        clone_this(&here, &desktop).unwrap();
        let at = |args: &[&str]| output("git", args, Some(&desktop)).unwrap();
        assert_eq!(at(&["rev-parse", "HEAD"]), two);
        assert_eq!(at(&["status", "--porcelain"]), "");
        assert_eq!(at(&["rev-list", "--count", "HEAD"]), "2");
        assert_eq!(at(&["remote", "get-url", "--push", "origin"]), "no-push");
    }

    #[test]
    fn a_library_of_ours_is_in_a_build_once() {
        let package = |name: &str, from: &str| {
            format!("[[package]]\nname = \"{name}\"\nversion = \"1.0.0\"\nsource = \"{from}\"\n")
        };
        let ours = |tag: &str| format!("git+{HOME}/editor?tag={tag}#0123");
        let grid = format!("git+{HOME}/grid?tag=a#0123");
        let one =
            package("editor", &ours("a")) + &package("editor", &grid) + &package("b", "registry+x");
        assert!(one_of_each(&(one.clone() + &package("b", "registry+y"))).is_ok());
        let refused = one_of_each(&(one + &package("editor", &ours("b")))).unwrap_err();
        assert!(refused.contains("two versions of editor"), "{refused}");
    }

    #[test]
    fn a_lock_file_is_told_by_its_packages() {
        let window = "[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n";
        let more = format!("{window}dependencies = [\n]\n\n[[package]]\nname = \"b\"\n");
        let moved = more.replace("1.0.0", "1.0.1");
        assert!(packages(window).is_subset(&packages(&more)));
        assert!(!packages(window).is_subset(&packages(&moved)));
    }
}
