// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Privacy & permissions, Apps, Keyboard shortcuts and Notifications
//! show: the apps on the rail as the window mounted them, what each app
//! holds as the engine last said, the problem reports kept on this
//! computer, and the window's own keys.

use std::collections::{BTreeMap, BTreeSet};

use isonomic_proto::agents::kits::Remember;
use isonomic_proto::manifest::Manifest;
use isonomic_proto::permissions::{KitState, Permissions, RememberedApproval};
use reports::settings::Mode;
use reports::store::Pending;

use super::data::Loaded;

/// The kit that may be given folders.
pub const FILES_KIT: &str = "files";

/// The kit whose switch is "Web access".
pub const WEB_KIT: &str = "web";

/// One app on the rail, as its manifest names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The tool kits its manifest names, in its order.
    pub kits: Vec<String>,
}

impl InstalledApp {
    pub fn from_manifest(manifest: &Manifest) -> Self {
        let kits = manifest
            .capabilities
            .agents
            .as_ref()
            .map(|agents| agents.kits.clone())
            .unwrap_or_default();
        Self {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            kits,
        }
    }

    /// Whether its manifest names the kit `kit`.
    pub fn names_kit(&self, kit: &str) -> bool {
        self.kits.iter().any(|k| k == kit)
    }
}

/// A key the window handles: what it does, and its keys as the library
/// writes them (`cmd-q`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub name: String,
    pub keys: String,
}

/// What Privacy & permissions shows.
#[derive(Debug, Clone, Default)]
pub struct PrivacyData {
    /// Asked for since the page was last shown.
    pub asked: bool,
    /// How many times each app was asked for, by app id: an answer to an
    /// older ask is dropped.
    pub asks: BTreeMap<String, u64>,
    /// What each app holds, by app id.
    pub held: BTreeMap<String, Loaded<Permissions>>,
    /// The app whose permissions sub-page is open.
    pub open: Option<String>,
    /// Changes waiting for the engine: `link`, `web`, a folder's or an
    /// approval's id.
    pub busy: BTreeSet<String>,
    /// The last change the engine refused, in its words.
    pub failed: Option<String>,
    /// Clearing every remembered approval is under way.
    pub clearing: bool,
    /// What clearing them left undone, in the engine's words.
    pub clear_failed: Option<String>,
    /// The problem reports kept on this computer, oldest first.
    pub reports: Loaded<Vec<Pending>>,
    /// Whether problem reports are sent; `None` until read.
    pub report_mode: Option<Mode>,
    /// The last change to reports that could not be saved, in words.
    pub report_failed: Option<String>,
    /// How many times the report mode was changed: a read or a failed save
    /// from before the latest change does not put an older mode back.
    pub report_changes: u64,
    /// How many times the kept reports were read: only the latest read's
    /// list is shown.
    pub report_reads: u64,
}

impl PrivacyData {
    /// What `app` holds, once the engine has said.
    pub fn held(&self, app: &str) -> Option<&Permissions> {
        self.held.get(app).and_then(Loaded::ready)
    }

    /// Every remembered approval kept until revoked, by app.
    pub fn remembered(&self) -> Vec<(String, RememberedApproval)> {
        let mut all = Vec::new();
        for (app, held) in &self.held {
            if let Loaded::Ready(held) = held {
                all.extend(
                    always(held)
                        .into_iter()
                        .map(|approval| (app.clone(), approval.clone())),
                );
            }
        }
        all
    }
}

/// The approvals of `held` kept until revoked in Settings.
pub fn always(held: &Permissions) -> Vec<&RememberedApproval> {
    held.approvals
        .iter()
        .filter(|approval| approval.remember == Remember::Always)
        .collect()
}

/// Web access as the engine holds it for an app: `None` when its manifest
/// does not name the web kit.
pub fn web(held: &Permissions) -> Option<KitState> {
    held.kits
        .iter()
        .find(|switch| switch.kit == WEB_KIT)
        .map(|switch| switch.state)
}

/// One line for an app's row on Privacy & permissions.
pub fn summary(held: &Permissions) -> String {
    let folders = match held.folders.len() {
        0 => "No folders".to_string(),
        1 => "1 folder".to_string(),
        n => format!("{n} folders"),
    };
    let web = match web(held) {
        Some(KitState::On) => Some("web on"),
        Some(KitState::Off) => Some("web off"),
        Some(KitState::NotAsked) => Some("web not asked yet"),
        _ => None,
    };
    let approvals = match always(held).len() {
        0 => None,
        1 => Some("1 remembered approval".to_string()),
        n => Some(format!("{n} remembered approvals")),
    };
    let mut parts = vec![folders];
    parts.extend(web.map(str::to_string));
    parts.extend(approvals);
    parts.join(", ")
}

/// When a kept report was written, from its file name (milliseconds since
/// 1970 come first); `None` for a name that does not start so.
pub fn written_at(report: &Pending) -> Option<u64> {
    let name = report.path.file_name()?.to_str()?;
    name.split('-').next()?.parse().ok()
}

/// What a kept report is about, in words.
pub fn report_kind(report: &Pending) -> String {
    match report.document["kind"].as_str() {
        Some("panic") => "Isonomic stopped".to_string(),
        Some("hang") => "Isonomic stopped responding".to_string(),
        Some("app_failed") => "An app stopped".to_string(),
        Some(other) => format!("Report: {other}"),
        None => "Report".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn held(value: serde_json::Value) -> Permissions {
        serde_json::from_value(value).expect("permissions")
    }

    #[test]
    fn an_app_row_says_folders_web_and_approvals() {
        let none = held(json!({"app": "com.isonomic.chat"}));
        assert_eq!(summary(&none), "No folders");
        let some = held(json!({
            "app": "com.isonomic.chat",
            "folders": [{"id": "f1", "name": "Design", "path": "/d", "access": "read_write", "reachable": true}],
            "kits": [{"kit": "web", "state": "not_asked"}],
            "approvals": [
                {"id": "a1", "remember": "always"},
                {"id": "a2", "remember": "session"}
            ],
        }));
        assert_eq!(
            summary(&some),
            "1 folder, web not asked yet, 1 remembered approval"
        );
        assert_eq!(always(&some).len(), 1);
        assert_eq!(web(&some), Some(KitState::NotAsked));
    }

    #[test]
    fn a_report_s_time_comes_from_its_name() {
        let report = Pending {
            path: "/c/reports/pending/0001700000000000-panic.json".into(),
            bytes: String::new(),
            document: json!({"kind": "panic"}),
        };
        assert_eq!(written_at(&report), Some(1_700_000_000_000));
        assert_eq!(report_kind(&report), "Isonomic stopped");
    }
}
