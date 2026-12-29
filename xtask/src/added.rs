// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the bundle says for apps a build adds in `crates/more-apps`.
//!
//! macOS stops a program that asks for the microphone or for speech
//! recognition without a sentence saying what it is for. An added app that
//! asks brings its sentences in `crates/more-apps/usage.txt`, one a line,
//! `key = sentence`, for the keys in [`KEYS`]; `#` starts a comment. Without
//! that file, as in this repository, the bundle asks for nothing.

use std::collections::BTreeSet;
use std::path::Path;

/// Where an added app's sentences are, from the repository's root.
pub const USAGE: &str = "crates/more-apps/usage.txt";

const MICROPHONE: &str = "NSMicrophoneUsageDescription";
/// What may be asked for. Another key joins only with the entitlement the
/// hardened runtime wants for it, or a signed release would be refused what
/// an unsigned build is given.
const KEYS: [&str; 2] = [MICROPHONE, "NSSpeechRecognitionUsageDescription"];
/// What the hardened runtime wants beside the sentence.
const AUDIO_INPUT: &str = "com.apple.security.device.audio-input";

/// The added sentences as `Info.plist` lines; empty without the file.
pub fn plist_lines(desktop: &Path) -> Result<String, String> {
    match std::fs::read_to_string(desktop.join(USAGE)) {
        Ok(text) => lines_of(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!("{USAGE}: {error}")),
    }
}

/// Only the sentences in [`KEYS`]: an added app never changes what the app is.
pub fn lines_of(text: &str) -> Result<String, String> {
    let (mut lines, mut seen) = (String::new(), BTreeSet::new());
    for (at, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let wrong = |why: &str| format!("{USAGE}, line {}: {why}", at + 1);
        let (key, sentence) = line
            .split_once('=')
            .map(|(key, sentence)| (key.trim(), sentence.trim()))
            .ok_or_else(|| wrong("write `key = sentence`"))?;
        if !KEYS.contains(&key) {
            return Err(wrong(&format!("the key is one of {}", KEYS.join(", "))));
        }
        if sentence.is_empty() {
            return Err(wrong("the sentence is missing"));
        }
        if !seen.insert(key) {
            return Err(wrong("the key is there twice"));
        }
        let sentence = sentence
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        lines.push_str(&format!(
            "  <key>{key}</key>\n  <string>{sentence}</string>\n"
        ));
    }
    Ok(lines)
}

/// The window gets virtualization for local cells, and the microphone when its
/// `Info.plist` has a sentence for it.
pub fn entitlements(base: &str, info_plist: &str) -> Result<String, String> {
    let (before, after) = base
        .rsplit_once("</dict>")
        .ok_or("the entitlements file has no </dict>")?;
    let mut signed = format!("{before}  <key>com.apple.security.virtualization</key>\n  <true/>\n");
    if info_plist.contains(&format!("<key>{MICROPHONE}</key>")) {
        signed.push_str(&format!("  <key>{AUDIO_INPUT}</key>\n  <true/>\n"));
    }
    Ok(format!("{signed}</dict>{after}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "<plist>\n<dict>\n  <key>a</key>\n  <true/>\n</dict>\n</plist>\n";

    #[test]
    fn without_the_file_the_bundle_needs_no_microphone() {
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(plist_lines(empty.path()), Ok(String::new()));
        let plist = crate::edition::info_plist(&crate::edition::APP, "1.0.0", "1", false, "");
        assert!(!plist.contains("UsageDescription"));
        let signed = entitlements(BASE, &plist).unwrap();
        assert!(signed.contains("<key>com.apple.security.virtualization</key>"));
        assert!(!signed.contains(AUDIO_INPUT));
    }

    #[test]
    fn an_added_app_brings_its_sentences() {
        let text = "# Notes\n\nNSMicrophoneUsageDescription = Hears <you> & me = us.\n";
        let added = lines_of(text).unwrap();
        assert_eq!(
            added,
            "  <key>NSMicrophoneUsageDescription</key>\n  \
             <string>Hears &lt;you&gt; &amp; me = us.</string>\n"
        );
        let plist = crate::edition::info_plist(&crate::edition::APP, "1.0.0", "1", false, &added);
        assert!(plist.contains(&added));
        assert!(plist.trim_end().ends_with("</dict>\n</plist>"));
        let signed = entitlements(BASE, &plist).unwrap();
        assert!(signed.contains(&format!("<key>{AUDIO_INPUT}</key>\n  <true/>\n</dict>")));
        assert!(signed.contains("<key>a</key>"));
    }

    #[test]
    fn anything_else_stops_the_build() {
        for text in [
            "CFBundleIdentifier = com.example",
            "NSMicrophoneUsageDescription",
            "NSMicrophoneUsageDescription =",
            "NSCameraUsageDescription = x",
            "NSMicrophoneUsageDescription = a\nNSMicrophoneUsageDescription = b",
        ] {
            assert!(lines_of(text).is_err(), "{text}");
        }
    }
}
