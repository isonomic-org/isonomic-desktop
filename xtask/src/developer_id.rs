// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Developer ID signing and notarization: `cargo xtask release --sign`.
//!
//! The bundle is built and ad-hoc signed as always. With `--sign` the
//! release then signs it again with the Developer ID Application
//! certificate in the keychain (`ISONOMIC_SIGN_IDENTITY` picks one of
//! several): the hardened runtime and a secure timestamp on every program
//! and library, nested code first, the engine's helper app and the app
//! with their entitlements. The engine's carry its team's keychain access
//! group, which its provisioning profile allows (`engine_app`). The disk
//! image is signed too.
//!
//! Notarization runs when `ISONOMIC_NOTARY_PROFILE` names a `notarytool`
//! keychain profile (`ISONOMIC_NOTARY_KEYCHAIN` says which keychain holds
//! it, when it isn't the login keychain): submit, wait, staple, and ask
//! Gatekeeper. Without the profile the image is signed and not notarized,
//! and the manifest says so.
//!
//! `--sign` with no certificate is an error: a release asked to be signed
//! must never come out unsigned without anyone noticing.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::bundle::WINDOW_BIN;
use crate::release::{ENTITLEMENTS, ENV_NOTARY_PROFILE};
use crate::util;

/// The keychain that holds the notary profile, when not the login one.
pub const ENV_NOTARY_KEYCHAIN: &str = "ISONOMIC_NOTARY_KEYCHAIN";

/// How many files one `codesign` call takes.
const CHUNK: usize = 200;

/// The identity `--sign` uses, or why there is none.
pub fn identity() -> Result<String, String> {
    crate::release::identity().ok_or_else(|| {
        "--sign needs a Developer ID Application certificate in the keychain, and found none"
            .to_string()
    })
}

/// The `codesign` calls for the app, in order: nested code, the engine's
/// helper app (which signs the engine), the app (which signs the window
/// last), then a strict check. `code` is every program and library in the
/// app.
pub fn app_plan(
    app: &Path,
    identity: &str,
    code: &[PathBuf],
    entitlements: &Path,
    window_entitlements: &Path,
) -> Vec<Vec<String>> {
    let text = |path: &Path| path.to_string_lossy().to_string();
    let window = app.join("Contents/MacOS").join(WINDOW_BIN);
    let engine = crate::engine_app::program(app);
    let hardened = |extra: &[String]| -> Vec<String> {
        let mut call: Vec<String> = ["--force", "--options", "runtime", "--timestamp", "--sign"]
            .iter()
            .map(|part| part.to_string())
            .collect();
        call.push(identity.to_string());
        call.extend_from_slice(extra);
        call
    };
    let with_entitlements =
        |file: &Path, target: &Path| hardened(&["--entitlements".into(), text(file), text(target)]);

    let nested: Vec<String> = code
        .iter()
        .filter(|file| **file != window && **file != engine)
        .map(|file| text(file))
        .collect();
    let mut plan: Vec<Vec<String>> = nested.chunks(CHUNK).map(hardened).collect();
    plan.push(with_entitlements(
        entitlements,
        &crate::engine_app::bundle(app),
    ));
    plan.push(with_entitlements(window_entitlements, app));
    plan.push(vec![
        "--verify".into(),
        "--strict".into(),
        "--deep".into(),
        text(app),
    ]);
    plan
}

/// Sign the built app with `identity`, replacing its ad-hoc signature.
pub fn sign_app(app: &Path, identity: &str) -> Result<(), String> {
    use crate::engine_app;
    let entitlements = util::desktop_root().join(ENTITLEMENTS);
    let read = |file: &Path| {
        std::fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))
    };
    let base = read(&entitlements)?;
    let window = crate::added::entitlements(&base, &read(&app.join("Contents/Info.plist"))?)?;
    let team = engine_app::team(identity).ok_or_else(|| format!("\"{identity}\" names no team"))?;
    let helper_id = engine_app::read_id(app)?;
    engine_app::embed_profile(app, team, &helper_id)?;
    let engine = engine_app::entitlements(&base, team, &helper_id)?;
    // Beside the app: the disk image takes only the app.
    let window_file = app.with_extension("entitlements");
    let engine_file = app.with_extension("engine-entitlements");
    for (file, text) in [(&window_file, window), (&engine_file, engine)] {
        std::fs::write(file, text).map_err(|error| format!("{}: {error}", file.display()))?;
    }
    let mut code = Vec::new();
    crate::bundle::collect_mach_o(&app.join("Contents"), &mut code);
    for call in app_plan(app, identity, &code, &engine_file, &window_file) {
        util::run_quiet(
            Command::new("codesign").args(&call),
            "signing the app with the Developer ID",
        )?;
    }
    println!(
        "signing: \"{identity}\", {} programs and libraries",
        code.len()
    );
    Ok(())
}

/// The notary profile and its keychain, when notarization is set up.
fn notary() -> Option<(String, Option<String>)> {
    let set = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    Some((set(ENV_NOTARY_PROFILE)?, set(ENV_NOTARY_KEYCHAIN)))
}

/// Whether a signed release will be notarized too.
pub fn notarizes() -> bool {
    notary().is_some()
}

/// The `notarytool` arguments that submit `dmg` and wait for the answer.
pub fn submit_arguments(dmg: &Path, profile: &str, keychain: Option<&str>) -> Vec<String> {
    let mut call = vec![
        "notarytool".to_string(),
        "submit".into(),
        dmg.to_string_lossy().to_string(),
        "--keychain-profile".into(),
        profile.into(),
    ];
    if let Some(keychain) = keychain {
        call.extend(["--keychain".to_string(), keychain.to_string()]);
    }
    call.push("--wait".into());
    call
}

/// Sign the disk image, and notarize and staple it when a notary profile
/// is set. Returns whether it was notarized. Run before the image is
/// hashed: signing and stapling both change the file.
pub fn finish_image(dmg: &Path, identity: &str) -> Result<bool, String> {
    util::run_quiet(
        Command::new("codesign")
            .args(["--force", "--timestamp", "--sign", identity])
            .arg(dmg),
        "signing the disk image",
    )?;
    let Some((profile, keychain)) = notary() else {
        println!("notarization: skipped (no {ENV_NOTARY_PROFILE})");
        return Ok(false);
    };
    util::run(
        Command::new("xcrun").args(submit_arguments(dmg, &profile, keychain.as_deref())),
        "notarizing the disk image",
    )?;
    // Stapling fails when the notary service refused the image, so a
    // refusal never passes for a notarized release.
    util::run(
        Command::new("xcrun").args(["stapler", "staple"]).arg(dmg),
        "stapling the notarization ticket",
    )?;
    util::run(
        Command::new("spctl")
            .args([
                "--assess",
                "--type",
                "open",
                "--context",
                "context:primary-signature",
                "-v",
            ])
            .arg(dmg),
        "checking the disk image with Gatekeeper",
    )?;
    println!("notarization: accepted and stapled");
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_code_is_signed_before_the_engine_and_the_app_is_last() {
        let app = Path::new("/x/Isonomic.app");
        let macos = app.join("Contents/MacOS");
        let library = crate::engine_app::sidecars(app).join("db/lib/libdb.dylib");
        let code = [
            macos.join(WINDOW_BIN),
            crate::engine_app::program(app),
            library.clone(),
        ];
        let plan = app_plan(
            app,
            "Developer ID Application: I (T)",
            &code,
            Path::new("/e"),
            Path::new("/w"),
        );
        assert_eq!(plan.len(), 4);

        // Nested code: the library only, hardened, timestamped, no entitlements.
        assert_eq!(plan[0].last().unwrap(), &library.to_string_lossy());
        assert!(!plan[0].iter().any(|part| part.contains("MacOS")));
        assert!(!plan[0].contains(&"--entitlements".to_string()));

        assert!(plan[1]
            .last()
            .unwrap()
            .ends_with(crate::engine_app::ENGINE_APP));
        assert_eq!(plan[2].last().unwrap(), "/x/Isonomic.app");
        for call in &plan[..3] {
            assert_eq!(
                call[..6],
                [
                    "--force",
                    "--options",
                    "runtime",
                    "--timestamp",
                    "--sign",
                    "Developer ID Application: I (T)"
                ]
            );
        }
        for (call, file) in plan[1..3].iter().zip(["/e", "/w"]) {
            let at = call.iter().position(|p| p == "--entitlements").unwrap();
            assert_eq!(call[at + 1], file);
        }
        assert_eq!(plan[3][0], "--verify");
        assert!(util::desktop_root().join(ENTITLEMENTS).is_file());
    }

    #[test]
    fn many_files_are_signed_in_several_calls() {
        let app = Path::new("/x/Isonomic.app");
        let code: Vec<PathBuf> = (0..CHUNK + 1)
            .map(|n| app.join(format!("Contents/Resources/sidecars/db/lib/{n}.dylib")))
            .collect();
        let plan = app_plan(app, "id", &code, Path::new("/e"), Path::new("/w"));
        // Two calls of nested code, the engine, the app, the check.
        assert_eq!(plan.len(), 5);
        assert_eq!(plan[1].len(), 6 + 1);
    }

    #[test]
    fn the_submission_waits_and_names_the_keychain_when_there_is_one() {
        let dmg = Path::new("/x/I.dmg");
        let plain = submit_arguments(dmg, "p", None);
        assert_eq!(
            plain,
            [
                "notarytool",
                "submit",
                "/x/I.dmg",
                "--keychain-profile",
                "p",
                "--wait"
            ]
        );
        let kept = submit_arguments(dmg, "p", Some("/k"));
        assert_eq!(kept[5..], ["--keychain", "/k", "--wait"]);
    }
}
