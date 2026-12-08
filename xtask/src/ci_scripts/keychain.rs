// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `packaging/ci/mac-keychain.sh` with stand-ins for the Mac's tools: what
//! each is given, and that no password is on a command line.

use super::{run, script, Ran, Scratch};

const P12_PASSWORD: &str = "the p12 password";
const LOGIN: &str = "/Users/build/Library/Keychains/login.keychain-db";

fn world(name: &str) -> Scratch {
    let scratch = Scratch::new(name);
    scratch.tool(
        "security",
        &format!(
            r#"case "$1" in
-i) cat >> "$SEEN" ;;
find-identity)
    [ -n "${{NO_IDENTITY:-}}" ] || echo '  1) 0A1B "Developer ID Application: Isonomic (TEAM)"' ;;
list-keychains)
    case "$*" in *" -s"*) ;; *) echo '    "{LOGIN}"' ;; esac ;;
esac"#
        ),
    );
    scratch.tool("xcrun", "cat \"$5\" >> \"$SEEN\"");
    scratch
}

fn keychain(scratch: &Scratch, step: &str, env: &[(&str, &str)]) -> Ran {
    let mut command = scratch.command("bash", &scratch.0);
    command
        .arg(script("mac-keychain.sh"))
        .arg(step)
        .env("RUNNER_TEMP", &scratch.0)
        .env("GITHUB_OUTPUT", scratch.path("output"))
        .env("GITHUB_ENV", scratch.path("env"))
        .env("SEEN", scratch.path("seen"))
        .envs(env.iter().copied());
    run(command)
}

/// "the certificate" and "the notary key", in base64.
const SIGN: [(&str, &str); 2] = [
    ("ISONOMIC_SIGN_P12", "dGhlIGNlcnRpZmljYXRl"),
    ("ISONOMIC_SIGN_P12_PASSWORD", P12_PASSWORD),
];
const NOTARY: [(&str, &str); 3] = [
    ("ISONOMIC_NOTARY_KEY", "dGhlIG5vdGFyeSBrZXk="),
    ("ISONOMIC_NOTARY_KEY_ID", "KEYID"),
    ("ISONOMIC_NOTARY_ISSUER", "ISSUER"),
];

#[test]
fn the_certificate_goes_into_a_keychain_of_the_run() {
    let scratch = world("keychain");
    let ran = keychain(&scratch, "add", &[SIGN.as_slice(), &NOTARY].concat());
    assert!(ran.ok, "{}", ran.text);
    let path = scratch.path("isonomic-release.keychain-db");
    let path = path.to_str().unwrap();

    // The commands `security -i` read, with both passwords in them.
    let seen = scratch.read("seen");
    let unlock = seen
        .lines()
        .find(|line| line.starts_with("unlock-keychain -p "))
        .unwrap();
    let password = unlock.split('"').nth(1).unwrap();
    assert_eq!(password.len(), 48, "{unlock}");
    assert!(seen.contains(&format!("create-keychain -p \"{password}\" \"{path}\"")));
    assert!(seen.contains(&format!(
        "-P \"{P12_PASSWORD}\" -A -t cert -f pkcs12 -k \"{path}\""
    )));
    // Neither is on any command line, nor in the log.
    let calls = scratch.calls();
    for secret in [password, P12_PASSWORD] {
        assert!(!calls.contains(secret), "{calls}");
        assert!(!ran.text.contains(secret), "{}", ran.text);
    }

    // The run's keychain is searched first, then the account's own.
    assert!(calls.contains(&format!(
        "security list-keychains -d user -s {path} {LOGIN}\n"
    )));
    assert_eq!(
        scratch.read("output"),
        format!("keychain={path}\nflag=--sign\n")
    );
    // The notary key was a file while it was stored, and is gone.
    assert!(seen.ends_with("the notary key"), "{seen}");
    assert!(calls.contains(&format!("--key-id KEYID --issuer ISSUER --keychain {path}")));
    assert_eq!(
        scratch.read("env"),
        format!("ISONOMIC_NOTARY_PROFILE=isonomic-release\nISONOMIC_NOTARY_KEYCHAIN={path}\n")
    );
    assert!(!scratch.path("sign.p12").exists());
    assert!(!scratch.path("notary.p8").exists());

    // Afterwards the account's keychains are as they were.
    assert!(keychain(&scratch, "remove", &[]).ok);
    let calls = scratch.calls();
    assert!(calls.contains(&format!("security list-keychains -d user -s {LOGIN}\n")));
    assert!(calls.ends_with(&format!("security delete-keychain {path}\n")));
}

#[test]
fn without_a_certificate_nothing_is_touched() {
    let scratch = world("no-certificate");
    let ran = keychain(&scratch, "add", &[]);
    assert!(ran.ok && ran.text.contains("ad-hoc"), "{}", ran.text);
    assert!(keychain(&scratch, "remove", &[]).ok);
    assert_eq!(scratch.calls(), "");
    assert_eq!(scratch.read("output"), "");
}

#[test]
fn without_notary_secrets_the_image_is_signed_only() {
    let scratch = world("no-notary");
    let ran = keychain(&scratch, "add", &SIGN);
    assert!(ran.ok, "{}", ran.text);
    assert!(scratch.read("output").ends_with("flag=--sign\n"));
    assert!(!scratch.calls().contains("xcrun"));
    assert_eq!(scratch.read("env"), "");
}

#[test]
fn a_certificate_that_did_not_import_stops_the_run() {
    let scratch = world("no-identity");
    let ran = keychain(
        &scratch,
        "add",
        &[SIGN.as_slice(), &[("NO_IDENTITY", "1")]].concat(),
    );
    assert!(
        !ran.ok && ran.text.contains("could not be put"),
        "{}",
        ran.text
    );
    // No --sign, and the keychain is named so that it can be removed.
    let output = scratch.read("output");
    assert!(
        output.starts_with("keychain=") && !output.contains("flag"),
        "{output}"
    );
    assert!(!scratch.path("sign.p12").exists());
    assert!(keychain(&scratch, "remove", &[]).ok);
    assert!(scratch.calls().contains("security delete-keychain"));
}

#[test]
fn a_password_the_import_cannot_take_is_refused() {
    for password in ["a\"b", "a\\b", "a\nb"] {
        let scratch = world("bad-password");
        let env = [SIGN[0], ("ISONOMIC_SIGN_P12_PASSWORD", password)];
        let ran = keychain(&scratch, "add", &env);
        assert!(
            !ran.ok && ran.text.contains("another password"),
            "{}",
            ran.text
        );
        assert_eq!(scratch.calls(), "");
    }
}
