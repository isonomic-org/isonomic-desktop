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
use ui::{App, Window};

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
        let press = || {
            let pressed = Arc::clone(&self.pressed);
            Rc::new(move |_: &mut Window, _: &mut App| {
                pressed.fetch_add(1, Ordering::Relaxed);
            })
        };
        AboutInputs {
            updates_on: has.is_object(),
            status: status(has).expect("a stage an update can be at"),
            relaunch: Some(Rc::new(move |_, _| {
                relaunched.fetch_add(1, Ordering::Relaxed);
            })),
            acknowledgements: Some(press()),
            report: Some(press()),
        }
    }
}
