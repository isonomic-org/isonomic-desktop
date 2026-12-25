// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The name this Mac was given, for "Setting up your workspace".

/// What the Mac is called until its name is read, and when it can't be.
pub const THIS_MAC: &str = concat!("This ", computer!());

/// The name this Mac was given, or [`THIS_MAC`] when it can't be read. It
/// runs a program and waits for it: keep it off the foreground thread.
pub fn name() -> String {
    let said = std::process::Command::new("scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok());
    shown(said.as_deref())
}

/// The name to show for what the Mac said its name is.
fn shown(said: Option<&str>) -> String {
    said.map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(THIS_MAC)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_trimmed_and_a_missing_one_is_this_mac() {
        assert_eq!(
            shown(Some("Sam\u{2019}s MacBook Pro\n")),
            "Sam\u{2019}s MacBook Pro"
        );
        assert_eq!(shown(Some(" \n")), THIS_MAC);
        assert_eq!(shown(None), THIS_MAC);
    }
}
