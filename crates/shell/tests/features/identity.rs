// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Onboarding over the real engine, through the window's own backend
//! (`shell::onboarding::engine::EngineBackend`): the terms, the Isonomic ID
//! and the choices kept at Finish; the recovery kit and "I saved it", as
//! Settings asks for them; all of it surviving a restart; and the kit
//! restoring the ID on another computer.

use std::sync::Arc;

use engine_link::settings::FileSettings;
use isonomic_app::SettingsStore;
use isonomic_proto::identity::{KitRestore, RecoveryWords};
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
fn onboarding_id_and_recovery_kit() {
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

    let client = rig.client();
    let kit = rig
        .block_on(within(CALL, "recovery kit", client.kit_export(true)))
        .unwrap();
    let words = kit.words.reveal().to_vec();
    t.check(
        "the recovery kit has 24 words",
        words.len() == 24,
        format!("{}", words.len()),
    );
    t.check("the kit is for this ID", kit.id == account.id, "");
    t.check(
        "the kit document holds the ID and not the words",
        kit.kit.contains(&account.id) && !holds_words(&kit.kit, &words),
        format!("{} bytes", kit.kit.len()),
    );
    let refused = rig.block_on(within(CALL, "kit without asking", client.kit_export(false)));
    t.check(
        "the kit is refused unless the person asked for it",
        refused.is_err(),
        format!("{:?}", refused.err()),
    );
    let before = rig
        .block_on(within(CALL, "kit status", client.kit_status()))
        .unwrap();
    let saved = rig.block_on(within(CALL, "kit saved", client.kit_saved()));
    let after = rig
        .block_on(within(CALL, "kit status", client.kit_status()))
        .unwrap();
    t.check(
        "\u{201c}I saved it\u{201d} is recorded",
        saved.is_ok() && before.saved_at.is_none() && after.saved_at.is_some(),
        format!("{:?} then {:?}", before.saved_at, after.saved_at),
    );

    let choices = Choices {
        models: vec!["a-model".into()],
        integrations: vec!["custom".into()],
        start_at_login: false,
        web_access: true,
        snapshots: false,
    };
    let finished = rig.block_on(within(CALL, "finish", backend.finish(choices)));
    t.check(
        "Finish keeps the choices",
        finished.is_ok(),
        format!("{finished:?}"),
    );
    drop(backend);

    // Quit and open again: the ID, the kit's state and the choices stay.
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
    let status = rig
        .block_on(within(CALL, "kit status", client.kit_status()))
        .unwrap();
    t.check(
        "the kit stays saved after a restart",
        status.saved_at.is_some(),
        "",
    );
    let kept = FileSettings::open(&rig.capsule).unwrap();
    let onboarding = kept.get("isonomic", "onboarding").unwrap_or_default();
    t.check(
        "the choices are read back after a restart",
        onboarding["web_access"] == true && onboarding["integrations"][0] == "custom",
        onboarding.to_string(),
    );
    t.check(
        "the accepted terms are read back",
        kept.get("isonomic", "terms")
            .is_some_and(|v| v["version"].is_string()),
        "",
    );

    // Another computer: its own new Capsule, restored from the kit.
    let other = rig.sibling("Other");
    rig.switch_to(other);
    rig.healthy();
    let client = rig.client();
    let mut wrong = words.clone();
    wrong.swap(0, 1);
    let bad = rig.block_on(within(
        CALL,
        "restore with the words out of order",
        client.kit_restore(KitRestore {
            kit: kit.kit.clone(),
            words: RecoveryWords::new(wrong),
            replace_unused: true,
        }),
    ));
    t.check(
        "a kit with the wrong words is refused",
        bad.is_err(),
        format!("{:?}", bad.err()),
    );
    let short = rig.block_on(within(
        CALL,
        "restore with 23 words",
        client.kit_restore(KitRestore {
            kit: kit.kit.clone(),
            words: RecoveryWords::new(words[..23].to_vec()),
            replace_unused: true,
        }),
    ));
    t.check("a kit with 23 words is refused", short.is_err(), "");
    let restored = rig.block_on(within(
        START,
        "restore",
        client.kit_restore(KitRestore {
            kit: kit.kit.clone(),
            words: RecoveryWords::new(words.clone()),
            replace_unused: true,
        }),
    ));
    match restored {
        Ok(restored) => {
            t.check(
                "the kit restores the same ID",
                restored.id == account.id,
                &restored.note,
            );
            t.check(
                "a restore hands out new words",
                restored.words.len() == 24 && restored.words.reveal() != words.as_slice(),
                "",
            );
            let id = rig
                .block_on(within(CALL, "identity.get", client.identity()))
                .unwrap();
            t.check(
                "the restored ID is this computer's now",
                id.id == account.id,
                "",
            );
        }
        Err(e) => {
            t.check("the kit restores the same ID", false, e.to_string());
        }
    }
    t.finish();
}

/// Whether `document` holds the recovery words: any three of them in a row,
/// as whole words, whatever separates or numbers them.
fn holds_words(document: &str, words: &[String]) -> bool {
    let tokens: Vec<String> = document
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let words: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    // Too few words to look for: the document cannot be shown not to hold
    // them, so the check fails.
    if words.len() < 3 {
        return true;
    }
    words
        .windows(3)
        .any(|run| tokens.windows(3).any(|seen| seen == run))
}
