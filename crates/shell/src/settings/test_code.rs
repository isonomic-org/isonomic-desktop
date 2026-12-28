// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The code of a sign-in with a test account, for the window to show: the
//! sign-in service for test accounts sends no mail, and leaves it in the
//! Capsule. The stand-in writes one file of mail; the account service's own
//! program for test accounts, run in its place, writes a file for each.
//! Only in the test version, and not where it signs in against a hosted
//! test service: that one mails the code to the address given.

use std::path::{Path, PathBuf};

use isonomic_proto::locate::ENV_CAPSULE_DIR;

/// Where the stand-in leaves its mail, in the Capsule.
const MAILBOX: &str = "test-sign-in/mailbox.txt";
/// Where the account service's program leaves each mail, as `NNNN.txt`.
const MAIL_FOLDER: &str = "test-sign-in/mailbox";
const TO: &str = "To: ";
/// How each says the code, at the start of a line.
const CODE: [&str; 2] = ["Your sign-in code is ", "Your Isonomic sign-in code is "];

/// The code last sent to `email`. Read on a thread of its own: it is asked
/// for where the window is drawn.
pub async fn sent_to(email: &str) -> Option<String> {
    if super::account_port::hosted_test_service() {
        return None;
    }
    let capsule = std::env::var_os(ENV_CAPSULE_DIR).map(PathBuf::from)?;
    let (found, mail) = futures::channel::oneshot::channel();
    std::thread::spawn(move || found.send(read(&capsule)));
    newest(&mail.await.ok()?, email)
}

/// Every mail in the Capsule, oldest first.
fn read(capsule: &Path) -> String {
    let mut mail = std::fs::read_to_string(capsule.join(MAILBOX)).unwrap_or_default();
    let mut files: Vec<PathBuf> = std::fs::read_dir(capsule.join(MAIL_FOLDER))
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "txt"))
        .collect();
    // Their names count up.
    files.sort();
    for file in files {
        mail.push_str(&std::fs::read_to_string(file).unwrap_or_default());
        mail.push('\n');
    }
    mail
}

fn newest(mail: &str, email: &str) -> Option<String> {
    let mut to = "";
    let mut code = None;
    for line in mail.lines() {
        if let Some(address) = line.strip_prefix(TO) {
            to = address;
        } else if let Some(digits) = CODE.iter().find_map(|says| line.strip_prefix(says)) {
            if to.eq_ignore_ascii_case(email) {
                code = Some(digits.trim().to_owned());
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

    #[test]
    fn the_account_service_s_mail_is_read_too_newest_last() {
        let capsule = std::env::temp_dir().join(format!("test-code-{}", std::process::id()));
        let folder = capsule.join(MAIL_FOLDER);
        std::fs::create_dir_all(&folder).unwrap();
        let mail = |code: &str| {
            format!(
                "To: ana@home.test\nSubject: {code} is your Isonomic code\n\n\
                 Your Isonomic sign-in code is {code}\n\nTEST ACCOUNTS ONLY.\n"
            )
        };
        std::fs::write(folder.join("0001.txt"), mail("111111")).unwrap();
        std::fs::write(folder.join("0001.html"), "<p>999999</p>").unwrap();
        std::fs::write(folder.join("0002.txt"), mail("222222")).unwrap();
        let said = newest(&read(&capsule), "ana@home.test");
        std::fs::remove_dir_all(&capsule).unwrap();
        assert_eq!(said.as_deref(), Some("222222"));
    }
}
