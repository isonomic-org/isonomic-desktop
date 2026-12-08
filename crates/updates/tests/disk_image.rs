// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Mac's download is a disk image: it is attached, the app in it is
//! copied beside the installed one under the installed one's name, the
//! copy's signature is verified, and the image is detached whatever
//! happened.
//!
//! - Everywhere: those steps in order, with stand-ins for the three
//!   system tools that take the same arguments.
//! - On a Mac, when asked for (`cargo test -p updates --test disk_image
//!   -- --ignored`): a real disk image and a real signature through the
//!   system's own tools.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use updates::feed::{Feed, Release};
use updates::install::{Install, Os, StageError};

fn release() -> Release {
    let entry = serde_json::json!({
        "name": "Isonomic", "version": "0.9.1", "build": "231",
        "file": "Isonomic-0.9.1-231.dmg", "size_bytes": 9,
        "sha256": "a".repeat(64), "os": "macos",
        "architectures": ["x86_64", "aarch64"],
    });
    let feed = updates::feed::document(vec![entry]);
    Feed::parse(feed.as_bytes()).unwrap().releases[0].clone()
}

fn program(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// An app bundle at `app` whose program says `label`.
fn app(app: &Path, label: &str) {
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>isonomic-desktop</string>
<key>CFBundleIdentifier</key><string>com.isonomic.desktop.test</string>
<key>CFBundleName</key><string>Isonomic</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{label}</string>
</dict></plist>
"#
    );
    program(
        &app.join("Contents/MacOS/isonomic-desktop"),
        &format!("#!/bin/sh\necho '{label}'\n"),
    );
    std::fs::write(app.join("Contents/Info.plist"), plist).unwrap();
}

/// The installed app, under a name of the person's choosing.
fn installed(dir: &Path) -> Install {
    let installed = dir.join("Applications/Isonomic 2.app");
    app(&installed, "old");
    Install::find(Os::Mac, &installed.join("Contents/MacOS/isonomic-desktop")).unwrap()
}

fn installed_program(install: &Install) -> String {
    std::fs::read_to_string(install.target.join("Contents/MacOS/isonomic-desktop")).unwrap()
}

/// Stand-ins for `hdiutil`, `ditto` and `codesign` in `dir/tools`. The
/// "disk image" they attach is a tar of the volume's contents; a
/// signature is valid unless the app holds a file called `tampered`.
/// Each call is noted in `dir/tools/calls`.
fn stand_ins(dir: &Path) -> PathBuf {
    let tools = dir.join("tools");
    let noted = r#"case "$1" in -* | /*) said="" ;; *) said=" $1" ;; esac
echo "$(basename "$0")$said" >> "$(dirname "$0")/calls""#;
    let hdiutil = format!(
        r#"#!/bin/sh
{noted}
case "$1" in
  attach)
    [ "$2 $3 $4 $5" = "-nobrowse -readonly -noautoopen -mountpoint" ] || exit 64
    exec tar -xf "$7" -C "$6" ;;
  detach)
    [ "$2" = "-force" ] || exit 64
    rm -rf "$3"/* ;;
  *) exit 64 ;;
esac
"#
    );
    let ditto = format!("#!/bin/sh\n{noted}\nexec cp -R \"$1\" \"$2\"\n");
    let codesign = format!(
        r#"#!/bin/sh
{noted}
[ "$1 $2 $3" = "--verify --deep --strict" ] || exit 64
[ ! -e "$4/Contents/tampered" ]
"#
    );
    program(&tools.join("hdiutil"), &hdiutil);
    program(&tools.join("ditto"), &ditto);
    program(&tools.join("codesign"), &codesign);
    tools
}

/// A stand-in disk image of the folder `volume`.
fn tar_image(dir: &Path, name: &str, volume: &Path) -> PathBuf {
    let image = dir.join(name);
    let made = Command::new("tar")
        .arg("-C")
        .arg(volume)
        .arg("-cf")
        .arg(&image)
        .arg(".")
        .status()
        .unwrap();
    assert!(made.success());
    image
}

fn calls(tools: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(tools.join("calls")).unwrap_or_default();
    let _ = std::fs::remove_file(tools.join("calls"));
    text.lines().map(str::to_string).collect()
}

#[test]
fn a_disk_image_is_attached_copied_from_verified_and_detached() {
    let dir = tempfile::tempdir().unwrap();
    let tools = stand_ins(dir.path());
    let install = installed(dir.path()).with_tools(&tools);
    let mount = install.staging().join("mount");

    // The image as a release has it: the app, and a way to Applications.
    let volume = dir.path().join("volume");
    app(&volume.join("Isonomic.app"), "new");
    std::fs::write(volume.join("Applications"), "").unwrap();
    let image = tar_image(dir.path(), "good.dmg", &volume);
    install.stage(&image, &release()).unwrap();
    assert_eq!(
        calls(&tools),
        ["hdiutil attach", "ditto", "codesign", "hdiutil detach"]
    );
    // Staged under the installed app's own name, and nothing left attached.
    let staged = install.staging().join("new/Isonomic 2.app");
    assert!(staged.join("Contents/MacOS/isonomic-desktop").is_file());
    assert!(staged.join("Contents/Info.plist").is_file());
    assert!(!mount.exists());
    assert_eq!(install.staged().unwrap().build, "231");
    assert!(installed_program(&install).contains("old"));
    // The click puts it in place.
    install.swap().unwrap();
    assert!(installed_program(&install).contains("new"));

    // An app whose signature does not verify is not staged, and the
    // image is detached all the same.
    std::fs::write(volume.join("Isonomic.app/Contents/tampered"), "").unwrap();
    let image = tar_image(dir.path(), "tampered.dmg", &volume);
    assert_eq!(
        install.stage(&image, &release()),
        Err(StageError::Refused(
            "the new app's signature is not valid".into()
        ))
    );
    assert_eq!(
        calls(&tools),
        ["hdiutil attach", "ditto", "codesign", "hdiutil detach"]
    );
    assert_eq!(install.staged(), None);
    assert!(!mount.exists());

    // An image with no app in it: nothing is copied.
    let empty = dir.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    std::fs::write(empty.join("README"), "x").unwrap();
    let image = tar_image(dir.path(), "empty.dmg", &empty);
    assert_eq!(
        install.stage(&image, &release()),
        Err(StageError::Refused(
            "the download does not hold Isonomic".into()
        ))
    );
    assert_eq!(calls(&tools), ["hdiutil attach", "hdiutil detach"]);
    assert_eq!(install.staged(), None);

    // Something that is not an image at all.
    let image = dir.path().join("not-an-image.dmg");
    std::fs::write(&image, "nothing").unwrap();
    assert_eq!(
        install.stage(&image, &release()),
        Err(StageError::Refused(
            "the download could not be unpacked".into()
        ))
    );
    assert_eq!(install.staged(), None);
    assert!(installed_program(&install).contains("new"));
}

#[test]
fn a_disk_that_fills_up_while_copying_is_this_machines_trouble_not_the_downloads() {
    let dir = tempfile::tempdir().unwrap();
    let tools = stand_ins(dir.path());
    let install = installed(dir.path()).with_tools(&tools);
    let volume = dir.path().join("volume");
    app(&volume.join("Isonomic.app"), "new");
    let image = tar_image(dir.path(), "good.dmg", &volume);
    // The copy stops, saying the disk is full.
    let full = "#!/bin/sh\necho 'ditto: No space left on device' >&2\nexit 1\n";
    program(&tools.join("ditto"), full);

    let why = install.stage(&image, &release()).unwrap_err();
    assert!(matches!(&why, StageError::Disk(_)), "{why}");
    // Detached all the same, and nothing staged.
    assert_eq!(calls(&tools), ["hdiutil attach", "hdiutil detach"]);
    assert_eq!(install.staged(), None);
    assert!(installed_program(&install).contains("old"));
}

/// The same with the system's own tools: a real disk image holding an
/// app with a real (ad-hoc) signature. Run on a Mac by hand; it attaches
/// a disk image, which a shared build machine may not allow.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "attaches a disk image: run on a Mac with -- --ignored"]
fn a_real_disk_image_is_staged_and_a_broken_signature_is_refused() {
    let run = |command: &mut Command| {
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{command:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    let image = |volume: &Path, to: &Path| {
        run(Command::new("/usr/bin/hdiutil")
            .args([
                "create", "-quiet", "-volname", "Isonomic", "-format", "UDZO",
            ])
            .arg("-srcfolder")
            .arg(volume)
            .arg(to));
    };
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path());
    let volume = dir.path().join("volume");
    let new = volume.join("Isonomic.app");
    app(&new, "new");
    run(Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-"])
        .arg(&new));

    let good = dir.path().join("good.dmg");
    image(&volume, &good);
    install.stage(&good, &release()).unwrap();
    let staged = install.staging().join("new/Isonomic 2.app");
    assert!(staged.join("Contents/MacOS/isonomic-desktop").is_file());
    assert!(!install.staging().join("mount").exists());
    install.swap().unwrap();
    assert!(installed_program(&install).contains("new"));

    // Changed after it was signed.
    std::fs::write(new.join("Contents/Info.plist"), "<plist/>").unwrap();
    let broken = dir.path().join("broken.dmg");
    image(&volume, &broken);
    assert_eq!(
        install.stage(&broken, &release()),
        Err(StageError::Refused(
            "the new app's signature is not valid".into()
        ))
    );
    assert_eq!(install.staged(), None);
    assert!(!install.staging().join("mount").exists());
}
