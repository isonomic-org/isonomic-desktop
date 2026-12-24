// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The code of a sign-in with a test account, for the window to show: the
//! stand-in service sends no mail, and leaves it in a file of the Capsule.
//! Only in the test version.

use std::path::{Path, PathBuf};

use isonomic_proto::locate::ENV_CAPSULE_DIR;

/// Where the stand-in leaves its mail, in the Capsule.
const MAILBOX: &str = "test-sign-in/mailbox.txt";
const TO: &str = "To: ";
const CODE: &str = "Your sign-in code is ";

/// The code last sent to `email`. Read on a thread of its own: it is asked
/// for where the window is drawn.
pub async fn sent_to(email: &str) -> Option<String> {
    let path = mailbox(std::env::var_os(ENV_CAPSULE_DIR).map(PathBuf::from)?);
    let (found, mail) = futures::channel::oneshot::channel();
    std::thread::spawn(move || found.send(std::fs::read_to_string(path)));
    newest(&mail.await.ok()?.ok()?, email)
}

fn mailbox(capsule: PathBuf) -> PathBuf {
    capsule.join(Path::new(MAILBOX))
}

fn newest(mail: &str, email: &str) -> Option<String> {
    let mut to = "";
    let mut code = None;
    for line in mail.lines() {
        if let Some(address) = line.strip_prefix(TO) {
            to = address;
        } else if let Some(digits) = line.strip_prefix(CODE) {
            if to.eq_ignore_ascii_case(email) {
                code = Some(digits.to_owned());
            }
        }
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_code_to_an_address_is_its_own() {
        let mail = "To: ana@home.test\nYour sign-in code is 111111\nTEST\n\n\
                    To: ana@home.test\nYour sign-in code is 222222\nTEST\n\n\
                    To: ana@home.test\nA new computer signed in to your account.\nTEST\n\n\
                    To: ben@home.test\nYour sign-in code is 333333\nTEST\n\n";
        assert_eq!(newest(mail, "Ana@home.test").as_deref(), Some("222222"));
        assert_eq!(newest(mail, "ben@home.test").as_deref(), Some("333333"));
        assert_eq!(newest(mail, "cy@home.test"), None);
    }
}
