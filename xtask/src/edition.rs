// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which app is built: Isonomic, or Isonomic Test.
//!
//! The test version signs in with test accounts, against a stand-in service
//! it carries and starts itself or a hosted test service it was built for,
//! because the real one is not there yet. It
//! is another app to the system: its own name and identifier, its own
//! Capsule folder (`engine_link::test_version`), no `isonomic://` links, no
//! login item and no updates. It goes to nobody but the people testing, and
//! no workflow here builds it.

use std::path::PathBuf;

use crate::bundle::{MINIMUM_MACOS, WINDOW_BIN};
use crate::util;

/// One of the apps this repository builds.
#[derive(Debug, PartialEq, Eq)]
pub struct Edition {
    /// Its name, and its bundle's.
    pub name: &'static str,
    /// Its bundle identifier.
    pub id: &'static str,
    /// Whether macOS opens `isonomic://` links in it.
    pub links: bool,
    /// Whether it signs in against the stand-in service.
    pub test_sign_in: bool,
    /// The note a person reads before they open it the first time.
    pub first_open: &'static str,
    /// Where `cargo xtask release` puts it.
    pub release_folder: &'static str,
}

/// The app.
pub const APP: Edition = Edition {
    name: "Isonomic",
    id: "com.isonomic.desktop",
    links: true,
    test_sign_in: false,
    first_open: "packaging/macos/first-open.md",
    release_folder: "dist/release",
};

/// The test version.
pub const TEST: Edition = Edition {
    name: "Isonomic Test",
    id: "com.isonomic.desktop.test",
    links: false,
    test_sign_in: true,
    first_open: "packaging/macos/first-open-test.md",
    release_folder: "dist/test-version",
};

/// The feature of the window and of the engine that signs in with test
/// accounts.
pub const TEST_SIGN_IN: &str = "test-sign-in";
/// The stand-in service, beside the window and the engine.
pub const SIGN_IN_SERVICE: &str = "email-login-test";

impl Edition {
    /// The test version when `test` is asked for.
    pub fn of(test: bool) -> &'static Self {
        if test {
            &TEST
        } else {
            &APP
        }
    }

    /// Forget the update settings for the test version: they are compiled
    /// into the window when set, and a test version that updated itself
    /// would turn into the app people download.
    pub fn keep_out_updates(&self) {
        if self.test_sign_in {
            std::env::remove_var(updates::ENV_URL);
            std::env::remove_var(updates::ENV_KEY);
        }
    }

    pub fn app_path(&self) -> PathBuf {
        util::desktop_root()
            .join("dist")
            .join(format!("{}.app", self.name))
    }
}

pub fn info_plist(
    edition: &Edition,
    version: &str,
    build: &str,
    icon: bool,
    added: &str,
) -> String {
    let entries = [
        ("CFBundleDevelopmentRegion", "en"),
        ("CFBundleDisplayName", edition.name),
        ("CFBundleExecutable", WINDOW_BIN),
        ("CFBundleIdentifier", edition.id),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", edition.name),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", build),
        ("LSMinimumSystemVersion", MINIMUM_MACOS),
    ];
    let mut body = String::new();
    for (key, value) in entries {
        body.push_str(&format!("  <key>{key}</key>\n  <string>{value}</string>\n"));
    }
    if icon {
        body.push_str(&format!(
            "  <key>CFBundleIconFile</key>\n  <string>{}</string>\n",
            crate::release::ICON_NAME
        ));
    }
    body.push_str("  <key>NSHighResolutionCapable</key>\n  <true/>\n");
    body.push_str(added);
    if edition.links {
        // Deep links: macOS opens isonomic:// URLs in this app.
        body.push_str(&format!(
            "  <key>CFBundleURLTypes</key>\n  <array>\n    <dict>\n      \
             <key>CFBundleURLName</key>\n      <string>{}</string>\n      \
             <key>CFBundleURLSchemes</key>\n      <array>\n        \
             <string>isonomic</string>\n      </array>\n    </dict>\n  </array>\n",
            edition.id
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n{body}</dict>\n</plist>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_names_the_window_and_the_isonomic_id() {
        let plist = info_plist(&APP, "1.2.3", "42", true, "");
        assert!(plist.contains("<key>CFBundleVersion</key>\n  <string>42</string>"));
        assert!(plist.contains("<key>CFBundleIconFile</key>\n  <string>AppIcon</string>"));
        assert!(!info_plist(&APP, "1.2.3", "42", false, "").contains("CFBundleIconFile"));
        assert!(plist
            .contains("<key>CFBundleIdentifier</key>\n  <string>com.isonomic.desktop</string>"));
        assert!(
            plist.contains("<key>CFBundleExecutable</key>\n  <string>isonomic-desktop</string>")
        );
        assert!(plist.contains("<string>1.2.3</string>"));
        assert!(plist.contains("<key>CFBundleURLSchemes</key>"));
        assert!(plist.contains("<string>isonomic</string>"));
        assert!(plist.trim_end().ends_with("</plist>"));
    }

    #[test]
    fn the_test_version_is_another_app_and_takes_no_links() {
        let plist = info_plist(&TEST, "1.2.3", "42", true, "");
        assert!(plist.contains("<string>com.isonomic.desktop.test</string>"));
        assert!(plist.contains("<key>CFBundleName</key>\n  <string>Isonomic Test</string>"));
        assert!(!plist.contains("CFBundleURL"));
        assert_ne!(TEST.app_path(), APP.app_path());
        assert_ne!(TEST.release_folder, APP.release_folder);
    }

    /// Every way to build the app without asking for the test version, and
    /// every workflow here, leaves the stand-in out.
    #[test]
    fn only_the_test_version_signs_in_with_test_accounts() {
        assert_eq!(Edition::of(false), &APP);
        assert_eq!((APP.test_sign_in, TEST.test_sign_in), (false, true));
        let root = util::desktop_root();
        for part in ["bin/isonomic-desktop", "crates/shell", "crates/engine-link"] {
            let manifest = std::fs::read_to_string(root.join(part).join("Cargo.toml")).unwrap();
            let default = manifest
                .lines()
                .find(|line| line.starts_with("default ="))
                .unwrap_or_default();
            assert!(!default.contains(TEST_SIGN_IN), "{part}: {default}");
        }
        for folder in [".github/workflows", "packaging/ci"] {
            for file in std::fs::read_dir(root.join(folder)).unwrap().flatten() {
                let path = file.path();
                // This one plays the test version on machines that are
                // thrown away, and keeps none of it.
                if path.ends_with("app-stories.yml") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                for word in [
                    "test-version",
                    TEST_SIGN_IN,
                    SIGN_IN_SERVICE,
                    "all-features",
                ] {
                    let tests_only = word == "all-features" && path.ends_with("ci.yml");
                    assert!(
                        tests_only || !text.contains(word),
                        "{}: {word}",
                        path.display()
                    );
                }
            }
        }
    }
}
