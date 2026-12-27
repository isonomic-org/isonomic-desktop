// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The engine's own helper app inside Isonomic.app:
//!
//! ```text
//! Isonomic.app/Contents/Helpers/Isonomic Engine.app/Contents/
//!   Info.plist                     its own identifier, the app's + ".engine"
//!   MacOS/isonomic-capsule         the engine
//!   Resources/sidecars/...         the services the engine runs
//!   embedded.provisionprofile      in a signed release only
//! ```
//!
//! The engine keeps the account's key in the Mac's Secure Enclave. macOS
//! lets a Developer ID program do that only with a keychain access group
//! that a provisioning profile allows, and only a bundle can carry a
//! profile, so the engine has a bundle of its own. A release signed with
//! `--sign` takes the profile from `ISONOMIC_ENGINE_PROFILE`, and refuses to
//! go on without one: the key must never fall back to the login keychain
//! without anyone noticing.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::bundle::{ENGINE_BIN, MINIMUM_MACOS};

/// The helper's folder name, the same in every edition.
pub const ENGINE_APP: &str = "Isonomic Engine.app";
/// The engine's Developer ID provisioning profile, for `--sign`.
pub const ENV_ENGINE_PROFILE: &str = "ISONOMIC_ENGINE_PROFILE";

/// The helper's `Contents` in `app`.
pub fn contents(app: &Path) -> PathBuf {
    bundle(app).join("Contents")
}

/// The helper bundle in `app`.
pub fn bundle(app: &Path) -> PathBuf {
    app.join("Contents/Helpers").join(ENGINE_APP)
}

/// The engine program in `app`.
pub fn program(app: &Path) -> PathBuf {
    contents(app).join("MacOS").join(ENGINE_BIN)
}

/// Where the engine's services ship in `app`: where the engine looks,
/// beside its own `MacOS`.
pub fn sidecars(app: &Path) -> PathBuf {
    contents(app).join("Resources/sidecars")
}

/// The helper's identifier, for the app identified as `app_id`.
pub fn id(app_id: &str) -> String {
    format!("{app_id}.engine")
}

/// The helper's Info.plist. It shows nothing of its own: no Dock icon, no
/// menu.
pub fn info_plist(app_id: &str, version: &str, build: &str) -> String {
    let id = id(app_id);
    let entries = [
        ("CFBundleExecutable", ENGINE_BIN),
        ("CFBundleIdentifier", &id),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", "Isonomic Engine"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", build),
        ("LSMinimumSystemVersion", MINIMUM_MACOS),
    ];
    let mut body = String::new();
    for (key, value) in entries {
        body.push_str(&format!("  <key>{key}</key>\n  <string>{value}</string>\n"));
    }
    body.push_str("  <key>LSUIElement</key>\n  <true/>\n");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n{body}</dict>\n</plist>\n"
    )
}

/// The team of a Developer ID identity, "Developer ID Application: Name
/// (TEAMID)".
pub fn team(identity: &str) -> Option<&str> {
    let (_, rest) = identity.trim_end().rsplit_once('(')?;
    let team = rest.strip_suffix(')')?;
    let fits = !team.is_empty() && team.chars().all(|c| c.is_ascii_alphanumeric());
    fits.then_some(team)
}

/// The engine's entitlements: `base`, and this team's identifier for the
/// helper with its keychain access group, which the profile allows.
pub fn entitlements(base: &str, team: &str, helper_id: &str) -> Result<String, String> {
    let (before, after) = base
        .rsplit_once("</dict>")
        .ok_or("the entitlements file has no </dict>")?;
    let own = format!("{team}.{helper_id}");
    Ok(format!(
        "{before}  <key>com.apple.application-identifier</key>\n  <string>{own}</string>\n  \
         <key>com.apple.developer.team-identifier</key>\n  <string>{team}</string>\n  \
         <key>keychain-access-groups</key>\n  <array>\n    <string>{own}</string>\n  </array>\n\
         </dict>{after}"
    ))
}

/// The helper's identifier, as its Info.plist in `app` gives it.
pub fn read_id(app: &Path) -> Result<String, String> {
    let file = contents(app).join("Info.plist");
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (_, rest) = text
        .split_once("<key>CFBundleIdentifier</key>")
        .ok_or("the engine's Info.plist has no identifier")?;
    let start = rest.find("<string>").ok_or("no identifier")? + "<string>".len();
    let end = rest[start..].find("</string>").ok_or("no identifier")?;
    Ok(rest[start..start + end].to_string())
}

/// Put the profile named by `ISONOMIC_ENGINE_PROFILE` in the helper, once
/// it is seen to be for `team` and the helper.
pub fn embed_profile(app: &Path, team: &str, helper_id: &str) -> Result<(), String> {
    let profile = std::env::var_os(ENV_ENGINE_PROFILE)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| {
            format!(
                "--sign needs the engine's provisioning profile in {ENV_ENGINE_PROFILE}: without \
                 it the account's key can't be kept in the Secure Enclave"
            )
        })?;
    let decoded = Command::new("security")
        .args(["cms", "-D", "-i"])
        .arg(&profile)
        .output()
        .map_err(|e| format!("reading {}: {e}", profile.display()))?;
    let text = String::from_utf8_lossy(&decoded.stdout);
    let own = format!("{team}.{helper_id}");
    if !decoded.status.success() || !profile_allows(&text, &own) {
        return Err(format!(
            "{} is not a profile for {own} with its keychain access group",
            profile.display()
        ));
    }
    let to = contents(app).join("embedded.provisionprofile");
    std::fs::copy(&profile, &to).map_err(|e| format!("{}: {e}", to.display()))?;
    Ok(())
}

/// Whether a decoded profile is a Developer ID one (for every Mac, not a
/// list of devices) for `own`, and allows keychain groups.
fn profile_allows(decoded: &str, own: &str) -> bool {
    decoded.contains(&format!("<string>{own}</string>"))
        && decoded.contains("<key>keychain-access-groups</key>")
        && decoded.contains("<key>ProvisionsAllDevices</key>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_team_is_read_from_the_identity() {
        let identity = "Developer ID Application: Isonomic (TEAM123)";
        assert_eq!(team(identity), Some("TEAM123"));
        assert_eq!(team("Developer ID Application: Isonomic"), None);
        assert_eq!(team("Name (has space)"), None);
    }

    #[test]
    fn the_engine_claims_its_own_keychain_group() {
        let base = "<plist>\n<dict>\n  <key>a</key>\n  <true/>\n</dict>\n</plist>\n";
        let signed = entitlements(base, "TEAM123", "com.isonomic.desktop.engine").unwrap();
        let own = "<string>TEAM123.com.isonomic.desktop.engine</string>";
        assert_eq!(signed.matches(own).count(), 2, "{signed}");
        assert!(signed.contains("<key>keychain-access-groups</key>"));
        assert!(signed.contains("<key>a</key>"));
        assert!(signed.trim_end().ends_with("</dict>\n</plist>"));
        assert!(entitlements("<plist/>", "T", "x").is_err());
    }

    #[test]
    fn the_helper_is_its_own_bundle_and_shows_nothing() {
        let plist = info_plist("com.isonomic.desktop", "1.0.0", "7");
        assert!(plist.contains("<string>com.isonomic.desktop.engine</string>"));
        assert!(plist.contains(&format!("<string>{ENGINE_BIN}</string>")));
        assert!(plist.contains("<key>LSUIElement</key>\n  <true/>"));
        let app = Path::new("/A/Isonomic.app");
        let engine = "/A/Isonomic.app/Contents/Helpers/Isonomic Engine.app/Contents/MacOS";
        assert_eq!(program(app), Path::new(engine).join(ENGINE_BIN));
        assert!(sidecars(app).ends_with("Isonomic Engine.app/Contents/Resources/sidecars"));
    }

    #[test]
    fn a_profile_is_taken_only_for_the_helper_with_a_keychain_group() {
        let own = "TEAM123.com.isonomic.desktop.engine";
        let good = format!(
            "<key>application-identifier</key><string>{own}</string>\
             <key>keychain-access-groups</key><array><string>TEAM123.*</string></array>\
             <key>ProvisionsAllDevices</key><true/>"
        );
        assert!(profile_allows(&good, own));
        // A development profile, for a list of Macs, is not a release's.
        let listed = good.replace("ProvisionsAllDevices", "ProvisionedDevices");
        assert!(!profile_allows(&listed, own));
        assert!(!profile_allows(&good.replace(".engine", ".other"), own));
        let no_groups = format!("<key>application-identifier</key><string>{own}</string>");
        assert!(!profile_allows(&no_groups, own));
    }
}
