// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What an app asks for, in the person's words, and whether the person
//! has already let it in.
//!
//! An app's manifest names everything it may reach. Before the window asks
//! the engine for the app's token, it shows the person that list: one line
//! for each thing the manifest asks for. The person's yes is kept with the
//! window's settings, as the manifest it was given for, so the screen
//! comes back only when an app asks for something it was not given: an
//! app that asks for the same or less opens straight away.
//!
//! Both [`approved`] and [`remember`] reach the settings store, which may
//! touch the disk: callers run them off the foreground thread.

use isonomic_app::SettingsStore;
use isonomic_proto::manifest::{BlobAccess, Capabilities, Manifest, ModelAccess, Schema};
use isonomic_proto::permissions::FILES_KIT;
use serde_json::Value;

/// The window's own namespace in the settings store.
pub const WINDOW_SETTINGS: &str = "com.isonomic.desktop";

/// One thing an app asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// Stable, for the element id: `models`, `kit-files` and so on.
    pub id: String,
    pub title: String,
    /// What it means, or when the person is asked again.
    pub detail: Option<String>,
}

impl Ask {
    fn new(id: impl Into<String>, title: impl Into<String>, detail: Option<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            detail,
        }
    }
}

/// Every thing `manifest` asks for, in the order the screen shows them.
/// An app that asks for nothing still gets one line that says so.
pub fn asks(manifest: &Manifest) -> Vec<Ask> {
    let caps = &manifest.capabilities;
    let mut asks = Vec::new();
    if let Some(models) = &caps.models {
        let title = if models.any {
            "Use the models you install".to_string()
        } else {
            format!("Use {}", list(&models.ids))
        };
        let detail = if models.remote {
            "Also models from providers you connect, when you allow those."
        } else {
            "Only models that run on this Mac."
        };
        asks.push(Ask::new("models", title, Some(detail.into())));
    }
    if let Some(agents) = &caps.agents {
        asks.push(Ask::new(
            "agents",
            "Run assistant conversations of its own",
            Some("They stay on this Mac with the rest of your data.".into()),
        ));
        for kit in &agents.kits {
            asks.push(kit_ask(kit));
        }
    }
    if !manifest.schemas.is_empty() {
        let names: Vec<String> = manifest.schemas.iter().map(|s| s.name.clone()).collect();
        asks.push(Ask::new(
            "data",
            "Keep data of its own",
            Some(format!("Stored as {}.", list(&names))),
        ));
    }
    if let Some(sql) = caps.sql.as_ref().filter(|sql| !sql.schemas.is_empty()) {
        asks.push(Ask::new(
            "other-data",
            "Read data other apps keep",
            Some(format!("From {}.", list(&sql.schemas))),
        ));
    }
    if let Some(blobs) = &caps.blobs {
        let detail = blobs
            .max_bytes
            .map(|max| format!("Up to {} each.", size(max)));
        asks.push(Ask::new("files", "Store files of its own", detail));
    }
    if !caps.connections.is_empty() {
        let providers: Vec<String> = caps
            .connections
            .iter()
            .map(|c| c.provider.clone())
            .collect();
        asks.push(Ask::new(
            "connections",
            format!("Use your linked {} accounts", list(&providers)),
            None,
        ));
    }
    if !caps.egress.is_empty() {
        asks.push(Ask::new(
            "egress",
            format!("Reach {}", list(&caps.egress)),
            Some("You approve each site before it does.".into()),
        ));
    }
    if asks.is_empty() {
        asks.push(Ask::new(
            "nothing",
            "Nothing beyond its own window",
            Some("It can\u{2019}t reach your models, files or accounts.".into()),
        ));
    }
    asks
}

/// A tool kit the app may offer its conversations. Each one is asked about
/// again before it is first used, so the line says so.
fn kit_ask(kit: &str) -> Ask {
    let (title, detail) = match kit {
        FILES_KIT => (
            "Work with folders you link to it".to_string(),
            "It reads them; before it changes a file, it asks you.",
        ),
        "web" => (
            "Use the web".to_string(),
            "Only after you turn it on, the first time it asks.",
        ),
        other => (
            format!("Use the \u{201c}{other}\u{201d} tools"),
            "Only after you turn them on, the first time it asks.",
        ),
    };
    Ask::new(format!("kit-{kit}"), title, Some(detail.into()))
}

/// `a`, `a and b`, `a, b and c`.
fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A byte count as the person reads it.
fn size(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * MB;
    match bytes {
        b if b >= GB => format!("{} GB", b / GB),
        b if b >= MB => format!("{} MB", b / MB),
        b => format!("{} KB", b.div_ceil(1024).max(1)),
    }
}

fn key(app: &str) -> String {
    format!("approved.{app}")
}

/// What the person last let `app` reach: everything but the name, version
/// and icon, which change nothing the app may do.
fn reach(manifest: &Manifest) -> Value {
    serde_json::json!({
        "capabilities": manifest.capabilities,
        "schemas": manifest.schemas,
    })
}

/// What a kept yes was given for, read back from the store.
struct Given {
    capabilities: Capabilities,
    schemas: Vec<Schema>,
}

impl Given {
    /// `None` when what was kept can't be read: the person is asked again.
    fn read(kept: Value) -> Option<Self> {
        let part = |name: &str| kept.get(name).cloned().unwrap_or(Value::Null);
        let capabilities = match part("capabilities") {
            Value::Null => Capabilities::default(),
            caps => serde_json::from_value(caps).ok()?,
        };
        let schemas = match part("schemas") {
            Value::Null => Vec::new(),
            schemas => serde_json::from_value(schemas).ok()?,
        };
        Some(Self {
            capabilities,
            schemas,
        })
    }
}

/// Every item of `asked` is in `given`.
fn within<T: PartialEq>(asked: &[T], given: &[T]) -> bool {
    asked.iter().all(|a| given.contains(a))
}

/// An optional ask is covered when it is not made, or when what was given
/// covers it.
fn covered<T>(asked: &Option<T>, given: &Option<T>, covers: impl Fn(&T, &T) -> bool) -> bool {
    match (asked, given) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(asked), Some(given)) => covers(asked, given),
    }
}

fn models_within(asked: &ModelAccess, given: &ModelAccess) -> bool {
    (!asked.any || given.any)
        && (!asked.remote || given.remote)
        && (given.any || within(&asked.ids, &given.ids))
}

/// No limit is the engine's own, larger than any the app names.
fn blobs_within(asked: &BlobAccess, given: &BlobAccess) -> bool {
    match (asked.max_bytes, given.max_bytes) {
        (_, None) => true,
        (None, Some(_)) => false,
        (Some(asked), Some(given)) => asked <= given,
    }
}

/// Whether everything `manifest` asks for was already given.
fn asks_no_more(manifest: &Manifest, given: &Given) -> bool {
    let (asked, had) = (&manifest.capabilities, &given.capabilities);
    let sql = asked.sql.as_ref().map_or(&[][..], |s| &s.schemas[..]);
    let had_sql = had.sql.as_ref().map_or(&[][..], |s| &s.schemas[..]);
    within(sql, had_sql)
        && covered(&asked.models, &had.models, models_within)
        && within(&asked.connections, &had.connections)
        && within(&asked.egress, &had.egress)
        && covered(&asked.blobs, &had.blobs, blobs_within)
        && covered(&asked.agents, &had.agents, |a, g| within(&a.kits, &g.kits))
        && within(&manifest.schemas, &given.schemas)
}

/// Whether the person already let this app in with everything it asks for
/// now. It may ask for less than they allowed; asking for anything more
/// brings the screen back. Reads the store: run it off the foreground.
pub fn approved(store: &dyn SettingsStore, manifest: &Manifest) -> bool {
    store
        .get(WINDOW_SETTINGS, &key(&manifest.id))
        .and_then(Given::read)
        .is_some_and(|given| asks_no_more(manifest, &given))
}

/// Keep the person's yes to `manifest`. Writes the store: run it off the
/// foreground.
pub fn remember(store: &dyn SettingsStore, manifest: &Manifest) {
    store.set(WINDOW_SETTINGS, &key(&manifest.id), reach(manifest));
}

#[cfg(test)]
mod tests {
    use super::*;
    use isonomic_app::MemorySettings;
    use isonomic_proto::manifest::{
        AgentsAccess, BlobAccess, ConnectionAccess, ModelAccess, Schema, SqlAccess,
    };
    use isonomic_proto::Capabilities;

    fn manifest(capabilities: Capabilities) -> Manifest {
        Manifest {
            id: "com.isonomic.asks".into(),
            name: "Asks".into(),
            version: "0.1.0".into(),
            icon: "dot".into(),
            capabilities,
            schemas: vec![],
        }
    }

    fn titles(manifest: &Manifest) -> Vec<String> {
        asks(manifest).into_iter().map(|a| a.title).collect()
    }

    #[test]
    fn an_app_that_asks_for_nothing_says_so() {
        let got = asks(&manifest(Capabilities::default()));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].id, "nothing");
    }

    #[test]
    fn every_capability_has_its_line_in_order() {
        let mut m = manifest(Capabilities {
            models: Some(ModelAccess {
                any: true,
                ids: vec![],
                remote: true,
            }),
            agents: Some(AgentsAccess {
                kits: vec!["files".into(), "web".into(), "mail".into()],
            }),
            sql: Some(SqlAccess {
                schemas: vec!["notes".into(), "tasks".into()],
            }),
            blobs: Some(BlobAccess {
                max_bytes: Some(10 * 1024 * 1024),
            }),
            connections: vec![ConnectionAccess {
                provider: "calendar".into(),
            }],
            egress: vec!["a.example".into(), "b.example".into(), "c.example".into()],
        });
        m.schemas = vec![Schema {
            name: "chat".into(),
        }];
        assert_eq!(
            titles(&m),
            [
                "Use the models you install",
                "Run assistant conversations of its own",
                "Work with folders you link to it",
                "Use the web",
                "Use the \u{201c}mail\u{201d} tools",
                "Keep data of its own",
                "Read data other apps keep",
                "Store files of its own",
                "Use your linked calendar accounts",
                "Reach a.example, b.example and c.example",
            ]
        );
        let got = asks(&m);
        assert_eq!(got[7].detail.as_deref(), Some("Up to 10 MB each."));
        assert_eq!(got[6].detail.as_deref(), Some("From notes and tasks."));
        assert!(got[0].detail.as_deref().unwrap().contains("providers"));
    }

    #[test]
    fn named_models_are_listed_and_stay_on_this_mac() {
        let m = manifest(Capabilities {
            models: Some(ModelAccess {
                any: false,
                ids: vec!["small".into()],
                remote: false,
            }),
            ..Default::default()
        });
        let got = asks(&m);
        assert_eq!(got[0].title, "Use small");
        assert_eq!(
            got[0].detail.as_deref(),
            Some("Only models that run on this Mac.")
        );
    }

    #[test]
    fn a_yes_holds_until_the_app_asks_for_more() {
        let store = MemorySettings::default();
        let mut m = manifest(Capabilities::default());
        assert!(!approved(&store, &m));
        remember(&store, &m);
        assert!(approved(&store, &m));
        // A new version or name asks nothing new.
        m.version = "0.2.0".into();
        m.name = "Asks again".into();
        assert!(approved(&store, &m));
        m.capabilities.egress = vec!["example.com".into()];
        assert!(!approved(&store, &m));
    }

    fn everything() -> Manifest {
        let mut m = manifest(Capabilities {
            models: Some(ModelAccess {
                any: false,
                ids: vec!["small".into(), "large".into()],
                remote: true,
            }),
            agents: Some(AgentsAccess {
                kits: vec!["files".into(), "web".into()],
            }),
            sql: Some(SqlAccess {
                schemas: vec!["notes".into(), "tasks".into()],
            }),
            blobs: Some(BlobAccess {
                max_bytes: Some(10 * 1024 * 1024),
            }),
            connections: vec![ConnectionAccess {
                provider: "calendar".into(),
            }],
            egress: vec!["a.example".into(), "b.example".into()],
        });
        m.schemas = vec![Schema {
            name: "chat".into(),
        }];
        m
    }

    #[test]
    fn an_app_that_asks_for_less_is_not_asked_about_again() {
        let store = MemorySettings::default();
        let given = everything();
        remember(&store, &given);
        let less: Vec<fn(&mut Manifest)> = vec![
            |m| m.capabilities = Capabilities::default(),
            |m| m.schemas.clear(),
            |m| {
                m.capabilities
                    .models
                    .as_mut()
                    .unwrap()
                    .ids
                    .pop()
                    .map(drop)
                    .unwrap()
            },
            |m| m.capabilities.models.as_mut().unwrap().remote = false,
            |m| m.capabilities.agents.as_mut().unwrap().kits = vec!["web".into()],
            |m| m.capabilities.sql = None,
            |m| m.capabilities.blobs.as_mut().unwrap().max_bytes = Some(1024),
            |m| m.capabilities.connections.clear(),
            |m| m.capabilities.egress = vec!["b.example".into()],
        ];
        for (n, change) in less.into_iter().enumerate() {
            let mut m = given.clone();
            change(&mut m);
            assert!(approved(&store, &m), "less #{n}");
        }
    }

    #[test]
    fn an_app_that_asks_for_anything_more_is_asked_again() {
        let store = MemorySettings::default();
        remember(&store, &everything());
        let more: Vec<fn(&mut Manifest)> = vec![
            |m| {
                m.schemas.push(Schema {
                    name: "more".into(),
                })
            },
            |m| m.capabilities.models.as_mut().unwrap().any = true,
            |m| {
                m.capabilities
                    .models
                    .as_mut()
                    .unwrap()
                    .ids
                    .push("new".into())
            },
            |m| {
                m.capabilities
                    .agents
                    .as_mut()
                    .unwrap()
                    .kits
                    .push("mail".into())
            },
            |m| {
                m.capabilities
                    .sql
                    .as_mut()
                    .unwrap()
                    .schemas
                    .push("mail".into())
            },
            |m| m.capabilities.blobs.as_mut().unwrap().max_bytes = None,
            |m| m.capabilities.blobs.as_mut().unwrap().max_bytes = Some(u64::MAX),
            |m| {
                m.capabilities.connections.push(ConnectionAccess {
                    provider: "mail".into(),
                })
            },
            |m| m.capabilities.egress.push("c.example".into()),
        ];
        for (n, change) in more.into_iter().enumerate() {
            let mut m = everything();
            change(&mut m);
            assert!(!approved(&store, &m), "more #{n}");
        }
        // Nothing was given before: any ask is new.
        let fresh = MemorySettings::default();
        assert!(!approved(&fresh, &everything()));
        // A yes to an app that asked for nothing covers no more than that.
        let mut nothing = everything();
        nothing.capabilities = Capabilities::default();
        nothing.schemas.clear();
        remember(&fresh, &nothing);
        assert!(approved(&fresh, &nothing));
        assert!(!approved(&fresh, &everything()));
    }

    #[test]
    fn sizes_read_as_people_say_them() {
        assert_eq!(size(10), "1 KB");
        assert_eq!(size(5 * 1024 * 1024), "5 MB");
        assert_eq!(size(3 * 1024 * 1024 * 1024), "3 GB");
    }
}
