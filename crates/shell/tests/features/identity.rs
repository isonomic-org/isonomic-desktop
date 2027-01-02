// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Onboarding over the real engine, through the window's own backend
//! (`shell::onboarding::engine::EngineBackend`): the terms, the Isonomic ID
//! and the choices kept at Finish, all of it surviving a restart.

use std::sync::Arc;

use engine_link::settings::FileSettings;
use isonomic_app::SettingsStore;
use shell::onboarding::backend::{Backend, Choices};
use shell::onboarding::engine::EngineBackend;

use crate::rig::{within, Rig, Tally, CALL, START};

struct Kept(FileSettings);

impl SettingsStore for Kept {
    fn get(&self, app: &str, key: &str) -> Option<serde_json::Value> {
        self.0.get(app, key)
    }
    fn set(&self, app: &str, key: &str, value: serde_json::Value) {
        self.0.set(app, key, value)
    }
    fn remove(&self, app: &str, key: &str) {
        self.0.remove(app, key)
    }
}

fn settings(rig: &Rig) -> Arc<dyn SettingsStore> {
    Arc::new(Kept(FileSettings::open(&rig.capsule).unwrap()))
}

#[test]
fn onboarding_id_and_choices_are_kept() {
    let Some(mut rig) = Rig::start("onboarding") else {
        return;
    };
    let mut t = Tally::new("onboarding");
    rig.healthy();
    let backend = EngineBackend::new(rig.client(), settings(&rig), None);

    let accepted = rig.block_on(within(CALL, "accept terms", backend.accept_terms()));
    t.check(
        "terms accepted and kept",
        accepted.is_ok(),
        format!("{accepted:?}"),
    );

    let account = rig
        .block_on(within(START, "create the ID", backend.create_account()))
        .unwrap();
    t.check(
        "the Isonomic ID is there for onboarding to show",
        !account.id.is_empty(),
        format!("made by this call: {}", account.created),
    );
    let again = rig
        .block_on(within(
            CALL,
            "create the ID again",
            backend.create_account(),
        ))
        .unwrap();
    t.check(
        "asking again keeps the same ID",
        again.id == account.id && !again.created,
        "",
    );

    let choices = Choices {
        models: vec!["a-model".into()],
        integrations: vec!["custom".into()],
        start_at_login: false,
    };
    let finished = rig.block_on(within(CALL, "finish", backend.finish(choices)));
    t.check(
        "Finish keeps the choices",
        finished.is_ok(),
        format!("{finished:?}"),
    );
    drop(backend);

    // Quit and open again: the ID and the choices stay.
    let capsule = rig.capsule.clone();
    rig.switch_to(capsule);
    rig.healthy();
    let client = rig.client();
    let id = rig
        .block_on(within(CALL, "identity.get", client.identity()))
        .unwrap();
    t.check(
        "the ID survives a restart",
        id.id == account.id && !id.created,
        "",
    );
    let kept = FileSettings::open(&rig.capsule).unwrap();
    let onboarding = kept.get("isonomic", "onboarding").unwrap_or_default();
    t.check(
        "the choices are read back after a restart",
        onboarding["models"][0] == "a-model" && onboarding["integrations"][0] == "custom",
        onboarding.to_string(),
    );
    t.check(
        "the accepted terms are read back",
        kept.get("isonomic", "terms")
            .is_some_and(|v| v["version"].is_string()),
        "",
    );

    t.finish();
}
