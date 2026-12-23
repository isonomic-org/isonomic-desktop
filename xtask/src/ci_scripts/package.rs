// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `packaging/ci/package.sh` with a stand-in compiler: what the archive
//! holds, its hash and manifest, and how the Windows program is signed.

use std::path::PathBuf;

use super::{desktop, run, script, Ran, Scratch};

/// The compiler's stand-in: `cargo build` leaves a program, and the
/// engine's `cargo xtask fetch-sidecars` leaves a service tree with the
/// files a download leaves out.
const CARGO: &str = r#"case "$1 $2" in
"build --release")
    out=${CARGO_TARGET_DIR:-$PWD/target}/release
    mkdir -p "$out"
    echo "the program $4" > "$out/$4"
    cp "$out/$4" "$out/$4.exe" ;;
"xtask fetch-sidecars")
    [ -z "${NO_SERVICES:-}" ] || exit 0
    tree=sidecars/database-${3#--target=}
    mkdir -p "$tree/bin" "$tree/include" "$tree/.cache"
    echo database > "$tree/bin/database"
    echo header > "$tree/include/database.h"
    echo readme > "$tree/README.md"
    echo stamp > "$tree/.sha256"
    [ -n "${NO_NOTICES:-}" ] || echo "the services' licences" > sidecars/NOTICES.txt ;;
esac"#;

const HOST: &str = "x86_64-unknown-linux-gnu";
const STEM: &str = "Isonomic-0.9.0-1-linux-x86_64";

struct World {
    scratch: Scratch,
    desktop: PathBuf,
}

impl World {
    fn new(name: &str, engine: bool) -> Self {
        let scratch = Scratch::new(name);
        let desktop = desktop(&scratch, "work/isonomic-desktop");
        scratch.commit(&desktop, "the window");
        if engine {
            scratch.write("work/isonomic-capsule/Cargo.toml", "");
            scratch.write("work/isonomic-capsule/LICENSE", "the engine's licence\n");
            scratch.commit(&scratch.path("work/isonomic-capsule"), "the engine");
        }
        scratch.tool("cargo", CARGO);
        scratch.tool("rustc", &format!("echo 'host: {HOST}'"));
        Self { scratch, desktop }
    }

    fn package(&self, env: &[(&str, &str)]) -> Ran {
        let mut command = self.scratch.command("bash", &self.desktop);
        command.arg(script("package.sh")).envs(env.iter().copied());
        run(command)
    }

    fn release(&self, file: &str) -> PathBuf {
        self.desktop.join("dist/release").join(file)
    }

    fn manifest(&self, stem: &str) -> serde_json::Value {
        let text = std::fs::read_to_string(self.release(&format!("{stem}.json"))).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    /// The files in the Linux archive, sorted, without the folder's name.
    fn archive(&self) -> Vec<String> {
        let archive = self.release(&format!("{STEM}.tar.gz"));
        let mut command = self.scratch.command("tar", &self.desktop);
        command.arg("-tzf").arg(archive);
        let listing = run(command).text;
        let mut files: Vec<String> = listing
            .lines()
            .filter(|line| !line.ends_with('/'))
            .map(|line| line.trim_start_matches(&format!("{STEM}/")).to_string())
            .collect();
        files.sort();
        files
    }

    /// The archive's hash, as `sha256sum` gives it.
    fn hash(&self, file: &str) -> String {
        let bytes = std::fs::read(self.release(file)).unwrap();
        crate::dist::sha256_hex(&bytes)
    }
}

#[test]
fn the_linux_download_holds_the_window_the_engine_and_its_services() {
    let world = World::new("linux", true);
    let url = "https://updates.example/updates/stable.json";
    let ran = world.package(&[
        ("ISONOMIC_UPDATE_URL", url),
        ("ISONOMIC_UPDATE_KEY", "ABCDEF01\n"),
    ]);
    assert!(ran.ok, "{}", ran.text);
    assert_eq!(
        world.archive(),
        [
            "LICENSE",
            "LICENSE-isonomic-capsule",
            "NOTICES.txt",
            "isonomic-capsule",
            "isonomic-desktop",
            // Without the headers, the note and the stamp.
            &format!("sidecars/database-{HOST}/bin/database"),
        ]
    );
    let file = format!("{STEM}.tar.gz");
    let hash = world.hash(&file);
    let beside = std::fs::read_to_string(world.release(&format!("{file}.sha256"))).unwrap();
    assert_eq!(beside, format!("{hash}  {file}\n"));
    let manifest = world.manifest(STEM);
    assert_eq!(manifest["version"], "0.9.0");
    assert_eq!(manifest["build"], "1");
    assert_eq!(manifest["file"], file.as_str());
    assert_eq!(manifest["sha256"], hash.as_str());
    let size = std::fs::metadata(world.release(&file)).unwrap().len();
    assert_eq!(manifest["size_bytes"], size);
    assert_eq!(manifest["os"], "linux");
    assert_eq!(manifest["architectures"][0], "x86_64");
    assert_eq!(manifest["engine"], true);
    let engine = world.scratch.path("work/isonomic-capsule");
    let commit = world.scratch.git(&engine, &["rev-parse", "HEAD"]);
    assert_eq!(manifest["engine_commit"], commit.as_str());
    assert_eq!(manifest["services"][0], "database");
    assert_eq!(manifest["signed"], "none");
    // What the window was built to update from, as publishing compares it.
    assert_eq!(manifest["update_url"], url);
    assert_eq!(manifest["update_key"], "abcdef01");
    // The staging folder is gone.
    assert!(!world.desktop.join("dist/stage").exists());
}

#[test]
fn a_shared_build_folder_and_a_given_build_number_are_used() {
    let world = World::new("shared", true);
    let target = world.scratch.path("release-target");
    let ran = world.package(&[
        ("CARGO_TARGET_DIR", target.to_str().unwrap()),
        ("ISONOMIC_BUILD_NUMBER", "225"),
        ("NO_SERVICES", "1"),
    ]);
    assert!(ran.ok, "{}", ran.text);
    let manifest = world.manifest("Isonomic-0.9.0-225-linux-x86_64");
    assert_eq!(manifest["build"], "225");
    assert_eq!(manifest["services"].as_array().unwrap().len(), 0);
}

#[test]
fn without_an_engine_checkout_the_download_is_the_window() {
    let world = World::new("window", false);
    let ran = world.package(&[]);
    assert!(ran.ok, "{}", ran.text);
    assert_eq!(world.archive(), ["LICENSE", "isonomic-desktop"]);
    let manifest = world.manifest(STEM);
    assert_eq!(manifest["engine"], false);
    assert_eq!(manifest["engine_commit"], "");
}

#[test]
fn services_without_their_licences_are_refused() {
    let world = World::new("no-notices", true);
    let ran = world.package(&[("NO_NOTICES", "1")]);
    assert!(
        !ran.ok && ran.text.contains("licence notices"),
        "{}",
        ran.text
    );
    assert!(!world.release(&format!("{STEM}.tar.gz")).exists());
}

/// Windows, as far as a Linux machine can stand in for it: the system's
/// name and the Windows tools are stand-ins.
fn windows(name: &str) -> World {
    let world = World::new(name, false);
    let scratch = &world.scratch;
    scratch.tool("uname", "echo MINGW64_NT-10.0");
    scratch.tool("rustc", "echo 'host: x86_64-pc-windows-msvc'");
    scratch.tool("cygpath", "echo \"$2\"");
    scratch.tool("signtool", "");
    scratch.tool(
        "powershell",
        r#"case "$*" in
*Import-PfxCertificate*)
    # What the import reads from its environment, never from its arguments.
    echo "import: password=$ISONOMIC_WINDOWS_PFX_PASSWORD file=$(cat "$ISONOMIC_SIGN_PFX_FILE")" >> "$SEEN"
    [ -n "${NO_IMPORT:-}" ] || printf 'AB12CD34\r\n' ;;
*Remove-Item*) echo "forget: $ISONOMIC_SIGN_THUMBPRINT" >> "$SEEN" ;;
*Compress-Archive*)
    echo zip > "$(echo "$*" | sed "s/.*-DestinationPath '\(.*\)'.*/\1/")" ;;
esac"#,
    );
    world
}

const PASSWORD: &str = "the pfx password";
const WINDOWS_STEM: &str = "Isonomic-0.9.0-1-windows-x86_64";

fn signing<'a>(seen: &'a str, temp: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        // "the certificate", in base64.
        ("ISONOMIC_WINDOWS_PFX", "dGhlIGNlcnRpZmljYXRl"),
        ("ISONOMIC_WINDOWS_PFX_PASSWORD", PASSWORD),
        ("ISONOMIC_WINDOWS_TIMESTAMP_URL", "http://timestamp.test"),
        ("SEEN", seen),
        ("RUNNER_TEMP", temp),
    ]
}

#[test]
fn the_windows_program_is_signed_with_no_password_on_a_command_line() {
    let world = windows("windows-signed");
    let seen = world.scratch.path("seen");
    let temp = world.scratch.0.clone();
    let ran = world.package(&signing(seen.to_str().unwrap(), temp.to_str().unwrap()));
    assert!(ran.ok, "{}", ran.text);
    let calls = world.scratch.calls();
    assert!(!calls.contains(PASSWORD), "{calls}");
    assert!(!ran.text.contains(PASSWORD), "{}", ran.text);
    // The import read the password and the certificate; the program was
    // signed by thumbprint; the certificate was removed again.
    assert_eq!(
        world.scratch.read("seen"),
        format!("import: password={PASSWORD} file=the certificate\nforget: AB12CD34\n")
    );
    let sign = calls
        .lines()
        .find(|line| line.starts_with("signtool "))
        .unwrap();
    assert!(sign.contains("/sha1 AB12CD34"), "{sign}");
    assert!(sign.contains("/tr http://timestamp.test"), "{sign}");
    assert!(sign.ends_with("isonomic-desktop.exe"), "{sign}");
    assert!(!world.scratch.path("isonomic-sign.pfx").exists());
    let manifest = world.manifest(WINDOWS_STEM);
    assert_eq!(manifest["signed"], "authenticode");
    assert_eq!(manifest["os"], "windows");
    assert_eq!(manifest["file"], format!("{WINDOWS_STEM}.zip").as_str());
    assert_eq!(manifest["engine"], false);
}

#[test]
fn a_windows_certificate_that_does_not_import_stops_the_build() {
    let world = windows("windows-refused");
    let seen = world.scratch.path("seen");
    let temp = world.scratch.0.clone();
    let mut env = signing(seen.to_str().unwrap(), temp.to_str().unwrap());
    env.push(("NO_IMPORT", "1"));
    let ran = world.package(&env);
    assert!(
        !ran.ok && ran.text.contains("could not be imported"),
        "{}",
        ran.text
    );
    assert!(!world.scratch.calls().contains("signtool"));
    assert!(!world.scratch.path("isonomic-sign.pfx").exists());
    assert!(!world.release(&format!("{WINDOWS_STEM}.zip")).exists());
}

#[test]
fn without_a_certificate_the_windows_program_is_not_signed() {
    let world = windows("windows-unsigned");
    let ran = world.package(&[]);
    assert!(ran.ok, "{}", ran.text);
    assert!(!world.scratch.calls().contains("signtool"));
    assert_eq!(world.manifest(WINDOWS_STEM)["signed"], "none");
}
