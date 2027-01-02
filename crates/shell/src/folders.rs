// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The folders the person links to an app: what the app's sessions may
//! read, and change once the person approves each change.
//!
//! Only the window links and unlinks (`permissions.grant` and
//! `permissions.revoke` are the shell's alone), on the app's page in
//! Settings: the person picks a folder in the system's folder picker, and
//! the window links it to the app for reading and for changes that ask
//! first. Each "ask first" prompt is the app's own: it shows the engine's
//! approval in its conversation.

use std::path::Path;

use isonomic_proto::permissions::{FolderAccess, GrantPermission, Grantable, LinkFolder};

/// Link `path` to `app`: read without asking, and change only after the
/// person approves each change. Linking a linked path again sets its
/// access to that.
pub fn link_grant(app: &str, path: &Path) -> GrantPermission {
    GrantPermission {
        app: app.into(),
        grant: Grantable::Folder(LinkFolder {
            path: path.to_string_lossy().into_owned(),
            access: FolderAccess::ReadWrite,
        }),
        session: None,
        expires_at: None,
    }
}
