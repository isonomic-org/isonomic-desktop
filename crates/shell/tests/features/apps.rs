// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The app host's side of the engine: an app granted from its manifest,
//! then what it may and may not do under its own token: its schema, live
//! queries, blobs, events and sessions; and the SDK's own conformance
//! checks on the same engine.

use std::time::Duration;

use isonomic_proto::manifest::{AgentsAccess, BlobAccess, ModelAccess, Schema, SqlAccess};
use isonomic_proto::{Capabilities, Manifest, SqlValue};

use crate::rig::{within, Rig, Tally, CALL};

/// An app shaped like Chat: its sessions, any local model, its own schema.
pub fn chat_like(id: &str) -> Manifest {
    Manifest {
        id: id.into(),
        name: "Feature check".into(),
        version: "0.1.0".into(),
        icon: "dot".into(),
        capabilities: Capabilities {
            agents: Some(AgentsAccess::default()),
            models: Some(ModelAccess {
                any: true,
                ..Default::default()
            }),
            sql: Some(SqlAccess::default()),
            blobs: Some(BlobAccess::default()),
            ..Default::default()
        },
        schemas: vec![Schema {
            name: "feature_check".into(),
        }],
    }
}

#[test]
fn an_app_granted_and_kept_to_its_own() {
    let Some(rig) = Rig::start("apps") else {
        return;
    };
    let mut t = Tally::new("apps");
    rig.healthy();
    let client = rig.client();
    let token = rig
        .block_on(within(
            CALL,
            "grant",
            client.grant(chat_like("com.isonomic.features")),
        ))
        .unwrap();
    let app = client.scoped(token);
    t.check("an app is granted from its manifest", true, "");

    let sql = app.sql().in_schema("feature_check");
    let made = rig.block_on(sql.execute(
        "CREATE TABLE IF NOT EXISTS notes (id INT PRIMARY KEY, body TEXT)",
        vec![],
    ));
    t.check(
        "a table in its own schema",
        made.is_ok(),
        format!("{made:?}"),
    );
    let mut live = rig
        .block_on(sql.live("SELECT body FROM notes ORDER BY id", vec![]))
        .unwrap();
    let wrote = rig.block_on(sql.execute(
        "INSERT INTO notes (id, body) VALUES ($1, $2)",
        vec![SqlValue::Int(1), SqlValue::Text("first".into())],
    ));
    t.check(
        "a row written",
        wrote.as_ref().is_ok_and(|n| *n == 1),
        format!("{wrote:?}"),
    );
    let read = rig
        .block_on(sql.query("SELECT body FROM notes", vec![]))
        .unwrap();
    t.check(
        "the row read back",
        format!("{:?}", read).contains("first"),
        "",
    );
    let seen = rig.block_on(async {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match live.changed().await {
                    Some(rows) if format!("{rows:?}").contains("first") => return true,
                    Some(_) => continue,
                    None => return false,
                }
            }
        })
        .await
    });
    t.check("a live query sees the new row", seen.unwrap_or(false), "");
    let other = app.sql().in_schema("someone_else");
    let refused = rig.block_on(other.query("SELECT 1", vec![]));
    t.check("another app's schema is refused", refused.is_err(), "");
    let injected = rig.block_on(sql.query(
        "SELECT body FROM notes WHERE body = $1",
        vec![SqlValue::Text("x' OR '1'='1".into())],
    ));
    t.check(
        "a parameter is a value, never SQL",
        injected
            .as_ref()
            .is_ok_and(|rows| !format!("{rows:?}").contains("first")),
        "",
    );

    let bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let blob = rig.block_on(within(
        CALL,
        "blob put",
        app.blobs().put("application/octet-stream", &bytes),
    ));
    match blob {
        Ok(info) => {
            let back = rig.block_on(within(CALL, "blob get", app.blobs().get(&info.handle)));
            t.check(
                "a 300 KB blob round-trips",
                back.as_ref().is_ok_and(|(_, b)| *b == bytes),
                "",
            );
            let gone = rig.block_on(within(
                CALL,
                "blob delete",
                app.blobs().delete(&info.handle),
            ));
            let after = rig.block_on(within(CALL, "blob get", app.blobs().get(&info.handle)));
            t.check("a deleted blob is gone", gone.is_ok() && after.is_err(), "");
        }
        Err(e) => {
            t.check("a 300 KB blob round-trips", false, e.to_string());
        }
    }

    let events = app.events();
    let mut inbox = rig.block_on(events.subscribe(&["features.ping"])).unwrap();
    let sent =
        rig.block_on(events.publish("features.ping", serde_json::json!({"n": 1}).into(), None));
    let got =
        rig.block_on(async { tokio::time::timeout(Duration::from_secs(10), inbox.next()).await });
    t.check(
        "an event reaches its subscriber",
        sent.is_ok() && got.as_ref().is_ok_and(|e| e.is_some()),
        "",
    );

    let agents = app.agents();
    let presets = rig.block_on(within(CALL, "presets", agents.presets()));
    t.check(
        "presets are listed",
        presets.as_ref().is_ok_and(|p| !p.is_empty()),
        format!("{}", presets.as_ref().map_or(0, Vec::len)),
    );
    if let Some(preset) = presets.ok().and_then(|p| p.first().cloned()) {
        let session = rig.block_on(within(
            CALL,
            "create",
            agents.create(&preset.reference.id.to_string()),
        ));
        if let Ok(session) = session {
            let renamed = rig.block_on(agents.rename(&session, "Renamed"));
            let opened = rig.block_on(agents.open(&session));
            t.check(
                "a session is made, renamed and opened",
                renamed.is_ok() && opened.is_ok(),
                "",
            );
            let archived = rig.block_on(agents.archive(&session, true));
            t.check("a session is archived", archived.is_ok(), "");
        } else {
            t.check("a session is made", false, format!("{session:?}"));
        }
    }

    // Refusals: no capability, the shell's own calls, a bad manifest.
    let bare = Manifest {
        capabilities: Capabilities::default(),
        schemas: vec![],
        ..chat_like("com.isonomic.features.bare")
    };
    let bare = client.scoped(rig.block_on(client.grant(bare)).unwrap());
    t.check(
        "the models interface is refused without the capability",
        rig.block_on(bare.models().list()).is_err(),
        "",
    );
    let quit = rig.block_on(bare.call(isonomic_proto::Call::SystemShutdown));
    t.check("an app cannot stop the engine", quit.is_err(), "");
    t.check(
        "the engine is still running",
        rig.client().live().borrow().connected,
        "",
    );
    let bad = rig.block_on(client.grant(Manifest {
        id: "not an id".into(),
        ..chat_like("x")
    }));
    t.check(
        "a manifest with a malformed id is refused",
        bad.is_err(),
        "",
    );
    t.finish();
}

/// The engine's failures this suite knows are filed, by check name.
const KNOWN: &[(&str, &str)] = &[
    ("tokens.shell_only", "isonomic-capsule#88"),
    ("tokens.every_interface", "isonomic-capsule#88"),
    ("permissions.shell_only", "isonomic-capsule#88"),
    ("permissions.scoped", "isonomic-capsule#88"),
    ("permissions.request_needs_person", "isonomic-capsule#88"),
    ("agents.model_rules", "isonomic-capsule#114"),
];

#[test]
fn the_sdk_conformance_checks_on_the_real_engine() {
    let Some(rig) = Rig::start("conformance") else {
        return;
    };
    let mut t = Tally::new("conformance");
    rig.healthy();
    let config = engine_link::LinkConfig::from_environment().unwrap();
    let report = rig.block_on(within(
        Duration::from_secs(600),
        "the conformance checks",
        isonomic_conformance::run(config.engine_connector()),
    ));
    for (name, outcome) in &report.results {
        let detail = outcome.as_ref().err().cloned().unwrap_or_default();
        match KNOWN.iter().find(|(known, _)| known == name) {
            Some((_, issue)) => t.known(name, issue, outcome.is_ok(), detail),
            None => {
                t.check(name, outcome.is_ok(), detail);
            }
        }
    }
    t.finish();
}
