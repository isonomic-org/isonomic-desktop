// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the window is handed when it opens, read from the story's fixture:
//! the apps, their shortcuts and the state of updates.

use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use serde_json::Value;
use shell::settings::app_pages::InstalledApp;
use shell::settings::data_privacy::Shortcut;
use shell::settings::pages::about::AboutInputs;
use shell::updates::{UpdateStage, UpdateStatus};

use crate::world::World;

fn strings(value: &Value) -> Vec<String> {
    let list = value.as_array().into_iter().flatten();
    list.filter_map(|one| one.as_str().map(str::to_string))
        .collect()
}

pub fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// The state of updates as a fixture or a step writes it.
pub fn status(has: &Value) -> Result<UpdateStatus, String> {
    Ok(UpdateStatus {
        stage: match has["stage"].as_str() {
            Some("available") => UpdateStage::Available,
            Some("ready") => UpdateStage::Ready,
            Some("relaunching") => UpdateStage::Relaunching,
            None | Some("none") => UpdateStage::None,
            Some(odd) => return Err(format!("an update has no stage {odd:?}")),
        },
        version: text(&has["version"]),
        problem: has["problem"].as_str().map(str::to_string),
        unchecked: has["unchecked"].as_bool().unwrap_or(false),
        ..UpdateStatus::default()
    })
}

impl World {
    pub fn apps(&self) -> Vec<InstalledApp> {
        let list = self.fixture["apps"].as_array().into_iter().flatten();
        list.map(|app| InstalledApp {
            id: text(&app["id"]),
            name: text(&app["name"]),
            version: text(&app["version"]),
            icon: "chat".into(),
            own_page: None,
            kits: strings(&app["kits"]),
        })
        .collect()
    }

    pub fn shortcuts(&self) -> Vec<Shortcut> {
        let list = self.fixture["shortcuts"].as_object().into_iter().flatten();
        list.map(|(name, keys)| Shortcut {
            name: name.clone(),
            keys: text(keys),
        })
        .collect()
    }

    pub fn about(&self) -> AboutInputs {
        let has = &self.fixture["updates"];
        let relaunched = Arc::clone(&self.relaunched);
        let (opened, pressed) = (Arc::clone(&self.pressed), Arc::clone(&self.pressed));
        let reported = Arc::clone(&self.reported);
        AboutInputs {
            updates_on: has.is_object(),
            status: status(has).expect("a stage an update can be at"),
            relaunch: Some(Rc::new(move |_, _| {
                relaunched.fetch_add(1, Ordering::Relaxed);
            })),
            acknowledgements: Some(Rc::new(move |_, _| {
                opened.fetch_add(1, Ordering::Relaxed);
            })),
            report: if self.fixture["reports"].is_null() {
                None
            } else {
                Some(Rc::new(move |_, _| {
                    pressed.fetch_add(1, Ordering::Relaxed);
                    reported.fetch_add(1, Ordering::Relaxed);
                }))
            },
        }
    }
}
