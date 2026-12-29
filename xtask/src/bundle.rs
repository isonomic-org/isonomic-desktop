// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `cargo xtask bundle`: build `dist/Isonomic.app`.
//!
//! Layout (packaging spec):
//!
//! ```text
//! Isonomic.app/Contents/
//!   Info.plist
//!   MacOS/isonomic-desktop        the window, both architectures fused
//!   Helpers/Isonomic Engine.app/Contents/      the engine's own bundle (`engine_app`)
//!     MacOS/isonomic-capsule      the engine, both architectures fused
//!     Resources/sidecars/postgres-x86_64-apple-darwin/{bin,lib,share,...}
//!     Resources/sidecars/postgres-aarch64-apple-darwin/{bin,lib,share,...}
//!     Resources/sidecars/<name>/<program>      single programs, both architectures fused
//!   Resources/NOTICES.txt                      licences of what is bundled, from the engine
//! ```
//!
//! Directory trees ship once per architecture; the running engine picks the
//! tree for its own slice. Single programs are fused. What ships comes from
//! the engine repo's `sidecars.json` (see `sidecars`). Everything is signed
//! ad hoc.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::edition::{self, info_plist, Edition};
use crate::profile;
use crate::util::{self, megabytes};

pub const WINDOW_BIN: &str = "isonomic-desktop";
pub const ENGINE_BIN: &str = "isonomic-capsule";
/// The oldest macOS the app declares: 13.3, the minimum the bundled model
/// server is built for (every one of its programs and libraries names
/// it). The bundle step checks that no part of the app needs more.
pub const MINIMUM_MACOS: &str = "13.3";
const APPLE_SLICES: [&str; 2] = ["x86_64-apple-darwin", "aarch64-apple-darwin"];

pub struct Options {
    /// Build for this Mac's architecture only (faster; not universal).
    pub host_only: bool,
    /// Mount the SDK's example app in the window, to check app hosting and
    /// deep links by eye. Never for a release.
    pub example_app: bool,
    /// Print what Developer ID signing would run (or that it is skipped).
    pub sign_dry_run: bool,
    /// The check build for `self-check --full` and the UI stories: Isonomic
    /// UI's test support and automation port, marked
    /// `Contents/Resources/check-build`. Never for a release.
    pub check_build: bool,
    /// Which app: Isonomic, or the test version.
    pub edition: &'static Edition,
}

/// What `bundle` produced.
pub struct Built {
    pub app: PathBuf,
    pub targets: Vec<String>,
    pub bytes: u64,
    /// Size of each part, largest pieces of the bundle.
    pub parts: Vec<(String, u64)>,
}

impl Built {
    /// Measure an app that is already on disk (`report --no-build`).
    #[cfg(unix)]
    pub fn existing(app: PathBuf) -> Result<Self, String> {
        if !app.join("Contents/Info.plist").is_file() {
            return Err(format!(
                "no app at {}: run `cargo xtask bundle` first",
                app.display()
            ));
        }
        let sidecars = crate::engine_app::sidecars(&app);
        let targets = APPLE_SLICES
            .iter()
            .filter(|t| {
                std::fs::read_dir(&sidecars)
                    .map(|entries| {
                        entries
                            .flatten()
                            .any(|e| e.file_name().to_string_lossy().ends_with(&format!("-{t}")))
                    })
                    .unwrap_or(false)
            })
            .map(|t| t.to_string())
            .collect();
        Ok(Self::measure(app, targets))
    }

    fn measure(app: PathBuf, targets: Vec<String>) -> Self {
        let mut parts = Vec::new();
        let window = app.join("Contents/MacOS").join(WINDOW_BIN);
        for (name, file) in [
            (WINDOW_BIN, window),
            (ENGINE_BIN, crate::engine_app::program(&app)),
        ] {
            // What the file really holds, not what was asked for.
            let arches = util::output("lipo", &["-archs", &file.to_string_lossy()], None)
                .unwrap_or_else(|| "?".into());
            parts.push((format!("{name} ({arches})"), util::dir_size(&file)));
        }
        let sidecars = crate::engine_app::sidecars(&app);
        let mut shipped: Vec<String> = std::fs::read_dir(&sidecars)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        shipped.sort();
        for name in shipped {
            let part = format!("Resources/sidecars/{name}");
            parts.push((part, util::dir_size(&sidecars.join(&name))));
        }
        let bytes = util::dir_size(&app);
        Self {
            app,
            targets,
            bytes,
            parts,
        }
    }

    pub fn architectures(&self) -> String {
        let arches: Vec<&str> = self.targets.iter().map(|t| arch_of(t)).collect();
        if arches.len() > 1 {
            format!("universal ({})", arches.join(", "))
        } else {
            arches.join(", ")
        }
    }

    pub fn print(&self) {
        println!(
            "built {} · {} · {}",
            self.app.display(),
            self.architectures(),
            megabytes(self.bytes)
        );
        for (name, bytes) in &self.parts {
            println!("  {name:<52} {:>9}", megabytes(*bytes));
        }
    }
}

fn arch_of(triple: &str) -> &str {
    triple.split('-').next().unwrap_or(triple)
}

/// This Mac's own target triple.
pub fn host_target() -> String {
    format!("{}-apple-darwin", std::env::consts::ARCH)
}

pub fn run(options: &Options) -> Result<Built, String> {
    if !cfg!(target_os = "macos") {
        return Err("cargo xtask bundle builds a macOS app: run it on a Mac".to_string());
    }
    options.edition.keep_out_updates();
    let desktop = util::desktop_root();
    let capsule = util::capsule_root()?;
    let targets: Vec<String> = if options.host_only {
        vec![host_target()]
    } else {
        APPLE_SLICES.iter().map(|t| t.to_string()).collect()
    };

    for target in &targets {
        let window_features = window_features(options);
        let engine_features: &[&str] = match options.edition.test_sign_in {
            true => &["--features", edition::TEST_SIGN_IN],
            false => &[],
        };
        // A problem report names the same build as the app's Info.plist,
        // from the window and from the engine.
        let number = crate::release::build_number(&desktop);
        std::env::set_var(crate::release::ENV_BUILD_NUMBER, &number);
        let profile = profile::window(options.check_build);
        let window: Vec<&str> = window_features.iter().map(String::as_str).collect();
        build(&desktop, WINDOW_BIN, target, profile, &window, &[])?;
        let engine_env = [
            (ENV_ENGINE_BUILD, number),
            (ENV_ENGINE_COMMIT, engine_commit(&capsule)?),
        ];
        build(
            &capsule,
            ENGINE_BIN,
            target,
            profile::RELEASE,
            engine_features,
            &engine_env,
        )?;
        if options.edition.test_sign_in {
            let service = edition::SIGN_IN_SERVICE;
            build(
                &sign_in_service(&capsule),
                service,
                target,
                profile::RELEASE,
                &[],
                &[],
            )?;
        }
    }
    let mut fetch = util::cargo(&capsule);
    fetch.args(["xtask", "fetch-sidecars"]);
    if options.host_only {
        fetch.arg(format!("--target={}", targets[0]));
    }
    util::run(
        &mut fetch,
        "fetching PostgreSQL (cargo xtask fetch-sidecars)",
    )?;

    let app = options.edition.app_path();
    same_version(&capsule)?;
    let profile = profile::window(options.check_build);
    assemble(options.edition, &app, &targets, &desktop, &capsule, profile)?;
    if options.check_build {
        crate::selfcheck::mark_check_build(&app)?;
    }
    check_minimum(&app)?;
    crate::sidecars::check_notices(&app)?;
    crate::release::report_destination();
    sign(&app)?;
    if options.sign_dry_run {
        crate::release::sign_dry_run(&app);
    }
    Ok(Built::measure(app, targets))
}

/// Cargo's arguments for the features the window is built with.
fn window_features(options: &Options) -> Vec<String> {
    let features: Vec<&str> = [
        (options.example_app, "example-app"),
        (options.check_build, "check-build"),
        (options.edition.test_sign_in, edition::TEST_SIGN_IN),
    ]
    .into_iter()
    .filter_map(|(on, feature)| on.then_some(feature))
    .collect();
    match features.is_empty() {
        true => Vec::new(),
        false => vec!["--features".into(), features.join(",")],
    }
}

/// The checkout the stand-in sign-in service is built from: the identity
/// library the engine itself builds against.
fn sign_in_service(capsule: &Path) -> PathBuf {
    capsule.with_file_name("isonomic-id")
}

/// What the engine's problem reports carry: the bundle's build number and
/// the engine checkout's commit, read when the engine is compiled.
pub const ENV_ENGINE_BUILD: &str = "ISONOMIC_BUILD";
pub const ENV_ENGINE_COMMIT: &str = "ISONOMIC_ENGINE_COMMIT";

/// The engine checkout's full commit: a release must say what it ships.
fn engine_commit(capsule: &Path) -> Result<String, String> {
    util::output("git", &["rev-parse", "HEAD"], Some(capsule))
        .map(|rev| rev.trim().to_string())
        .filter(|rev| !rev.is_empty())
        .ok_or_else(|| format!("{} is not a git checkout", capsule.display()))
}

fn build(
    repo: &Path,
    package: &str,
    target: &str,
    profile: &str,
    extra: &[&str],
    env: &[(&str, String)],
) -> Result<(), String> {
    println!("building {package} for {target}");
    util::run(
        util::cargo(repo)
            .envs(env.iter().map(|(k, v)| (*k, v.as_str())))
            .args([
                "build",
                "--profile",
                profile,
                "--package",
                package,
                "--target",
                target,
            ])
            .args(extra)
            // Our own programs declare the same minimum as the app.
            .env("MACOSX_DEPLOYMENT_TARGET", MINIMUM_MACOS),
        &format!("building {package} for {target}"),
    )
}

/// The workspace version a `Cargo.toml` declares under `[workspace.package]`.
pub fn workspace_version(manifest: &str) -> Option<String> {
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[workspace.package]";
            continue;
        }
        if in_package {
            if let Some(value) = line.strip_prefix("version") {
                let value = value.trim_start().strip_prefix('=')?.trim();
                return Some(value.trim_matches('"').to_string());
            }
        }
    }
    None
}

/// One version for the product: the engine ships at the app's version.
fn same_version(capsule: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(capsule.join("Cargo.toml"))
        .map_err(|e| format!("reading the engine's Cargo.toml: {e}"))?;
    let engine =
        workspace_version(&text).ok_or("the engine's Cargo.toml names no workspace version")?;
    let app = env!("CARGO_PKG_VERSION");
    if engine != app {
        return Err(format!(
            "the engine is version {engine} and the app {app}: one version for the product, so move the engine to {app} first"
        ));
    }
    println!("version {app}, the same for the app and the engine");
    Ok(())
}

/// Refuse a bundle that holds a part needing a newer macOS than it declares.
fn check_minimum(app: &Path) -> Result<(), String> {
    let declared = crate::macho::parse_version(MINIMUM_MACOS).expect("a version");
    let above = crate::macho::above(app, declared);
    if above.is_empty() {
        println!("minimum macOS: {MINIMUM_MACOS}, met by every program and library in the app");
        return Ok(());
    }
    let mut message = format!("parts of the app need a newer macOS than {MINIMUM_MACOS}:");
    for part in crate::macho::summarize(app, &above) {
        let (major, minor) = part.minimum;
        let files = if part.files == 1 { "file" } else { "files" };
        message.push_str(&format!(
            "\n  {} ({}): macOS {major}.{minor}, {} {files}",
            part.name, part.arch, part.files
        ));
    }
    message.push_str("\nfiles:");
    for (path, arch, (major, minor)) in above.iter().take(10) {
        let shown = path.strip_prefix(app).unwrap_or(path);
        message.push_str(&format!("\n  {major}.{minor} {arch} {}", shown.display()));
    }
    if above.len() > 10 {
        message.push_str(&format!("\n  and {} more", above.len() - 10));
    }
    Err(message)
}

fn assemble(
    edition: &Edition,
    app: &Path,
    targets: &[String],
    desktop: &Path,
    capsule: &Path,
    window: &str,
) -> Result<(), String> {
    if app.exists() {
        std::fs::remove_dir_all(app).map_err(|e| format!("removing old {}: {e}", app.display()))?;
    }
    let contents = app.join("Contents");
    let macos = contents.join("MacOS");
    let engine_macos = crate::engine_app::contents(app).join("MacOS");
    let sidecars = crate::engine_app::sidecars(app);
    let resources = contents.join("Resources");
    for dir in [&macos, &resources, &engine_macos, &sidecars] {
        std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
    }

    let service = sign_in_service(capsule);
    // The window starts the sign-in service from beside itself.
    let mut programs = vec![
        (desktop, WINDOW_BIN, window, &macos),
        (capsule, ENGINE_BIN, profile::RELEASE, &engine_macos),
    ];
    if edition.test_sign_in {
        let service = service.as_path();
        programs.push((service, edition::SIGN_IN_SERVICE, profile::RELEASE, &macos));
    }
    for (repo, name, profile, into) in programs {
        let slices: Vec<PathBuf> = targets
            .iter()
            .map(|t| profile::built(repo, t, profile, name))
            .collect();
        fuse(&slices, &into.join(name))?;
    }

    crate::sidecars::ship(capsule, targets, &sidecars)?;
    crate::sidecars::ship_notices(capsule, &resources)?;
    crate::selfcheck::ship_script(desktop, &resources)?;

    let icon = crate::release::icon(desktop, &resources)?;
    let build = crate::release::build_number(desktop);
    println!("version {} (build {build})", env!("CARGO_PKG_VERSION"));
    let added = crate::added::plist_lines(desktop)?;
    let version = env!("CARGO_PKG_VERSION");
    let engine_plist = crate::engine_app::info_plist(edition.id, version, &build);
    let engine_info = crate::engine_app::contents(app).join("Info.plist");
    std::fs::write(engine_info, engine_plist)
        .map_err(|e| format!("the engine's Info.plist: {e}"))?;
    let plist = info_plist(edition, version, &build, icon, &added);
    std::fs::write(contents.join("Info.plist"), plist).map_err(|e| format!("Info.plist: {e}"))
}

/// One slice is copied; several are fused into one universal file.
pub fn fuse(slices: &[PathBuf], out: &Path) -> Result<(), String> {
    for slice in slices {
        if !slice.is_file() {
            return Err(format!("missing build output {}", slice.display()));
        }
    }
    if let [only] = slices {
        std::fs::copy(only, out).map_err(|e| format!("copying {}: {e}", only.display()))?;
        return Ok(());
    }
    util::run(
        Command::new("lipo")
            .arg("-create")
            .args(slices)
            .arg("-output")
            .arg(out),
        &format!("fusing {}", out.display()),
    )
}

/// Ad-hoc signing: every nested Mach-O file first, then the bundle, which
/// signs the main program last (codesign refuses a main program whose
/// nested code is still unsigned). Apple Silicon refuses to run unsigned
/// code, and an ad-hoc signature is enough on the machine that built it.
fn sign(app: &Path) -> Result<(), String> {
    let main = app.join("Contents/MacOS").join(WINDOW_BIN);
    let engine = crate::engine_app::program(app);
    let mut code = Vec::new();
    collect_mach_o(&app.join("Contents"), &mut code);
    code.retain(|file| *file != main && *file != engine);
    for chunk in code.chunks(200) {
        util::run_quiet(
            Command::new("codesign")
                .args(["--force", "--sign", "-", "--timestamp=none"])
                .args(chunk),
            "signing the bundled programs",
        )?;
    }
    // A bundle signs its main program; the engine's goes before the app's.
    util::run_quiet(
        Command::new("codesign")
            .args(["--force", "--sign", "-", "--timestamp=none"])
            .arg(crate::engine_app::bundle(app)),
        "signing the engine",
    )?;
    // Ad-hoc signing needs no hardened runtime exceptions.
    let file = app.with_extension("entitlements");
    let base = r#"<plist version="1.0"><dict></dict></plist>"#;
    let rights = crate::added::entitlements(base, "")?;
    std::fs::write(&file, rights).map_err(|error| format!("{}: {error}", file.display()))?;
    util::run_quiet(
        Command::new("codesign")
            .args([
                "--force",
                "--sign",
                "-",
                "--timestamp=none",
                "--entitlements",
            ])
            .arg(file)
            .arg(app),
        "signing the app",
    )?;
    util::run_quiet(
        Command::new("codesign")
            .args(["--verify", "--strict"])
            .arg(app),
        "verifying the app signature",
    )
}

pub fn collect_mach_o(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            collect_mach_o(&path, out);
        } else if meta.is_file() && is_mach_o(&path) {
            out.push(path);
        }
    }
}

/// Thin (32 or 64 bit, either byte order) or fat Mach-O.
pub fn is_mach_o(path: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 4];
    let read = std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut magic));
    read.is_ok()
        && matches!(
            u32::from_be_bytes(magic),
            0xfeed_face | 0xfeed_facf | 0xcefa_edfe | 0xcffa_edfe | 0xcafe_babe | 0xbeba_feca
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workspace_version_is_read_from_its_own_table() {
        let manifest = "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"0.9.0\"\nedition = \"2021\"\n\n[workspace.dependencies]\nversion = \"9\"\n";
        assert_eq!(workspace_version(manifest).as_deref(), Some("0.9.0"));
        assert_eq!(workspace_version("[package]\nversion = \"1\""), None);
        let ours = std::fs::read_to_string(util::desktop_root().join("Cargo.toml")).unwrap();
        assert_eq!(
            workspace_version(&ours).as_deref(),
            Some(env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn recognises_mach_o_headers() {
        let dir = std::env::temp_dir().join(format!("xtask-macho-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let thin = dir.join("thin");
        let fat = dir.join("fat");
        let text = dir.join("text");
        std::fs::write(&thin, [0xcf, 0xfa, 0xed, 0xfe, 7, 0, 0, 1]).unwrap();
        std::fs::write(&fat, [0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2]).unwrap();
        std::fs::write(&text, "#!/bin/sh\n").unwrap();
        assert!(is_mach_o(&thin));
        assert!(is_mach_o(&fat));
        assert!(!is_mach_o(&text));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_architectures() {
        let built = Built {
            app: PathBuf::from("/x.app"),
            targets: APPLE_SLICES.iter().map(|t| t.to_string()).collect(),
            bytes: 0,
            parts: Vec::new(),
        };
        assert_eq!(built.architectures(), "universal (x86_64, aarch64)");
    }
}
