// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Permission rows and scope comparison for an app manifest.
//! Save explicit approval separately from app settings and check it before each grant.

use isonomic_app::SettingsStore;
use isonomic_proto::manifest::{BlobAccess, Manifest, ModelAccess};
use isonomic_proto::permissions::FILES_KIT;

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
            "Only models that run on this computer."
        };
        asks.push(Ask::new("models", title, Some(detail.into())));
    }
    if let Some(agents) = &caps.agents {
        asks.push(Ask::new(
            "agents",
            "Run assistant conversations of its own",
            None,
        ));
        for kit in &agents.kits {
            asks.push(kit_ask(kit));
        }
        if let Some(skills) = &agents.skills {
            asks.push(Ask::new("skills", "Use enabled skills", None));
            if skills.save {
                asks.push(Ask::new(
                    "save-skills",
                    "Propose personal skills for approval",
                    None,
                ));
            }
        }
    }
    if caps.agent.is_some() {
        asks.push(Ask::new(
            "assistant",
            "Access your personal assistant’s channels, threads and messages",
            None,
        ));
    }
    if let Some(memory) = &caps.memory {
        asks.push(Ask::new("memory", "Keep memories of its own", None));
        if memory.user {
            asks.push(Ask::new(
                "shared-memory",
                "Read your shared memories",
                Some("It can add, edit or forget a shared memory when you ask it to.".into()),
            ));
        }
    }
    if caps.wallet.is_some() {
        asks.push(Ask::new(
            "wallet",
            "Ask you to approve wallet transactions",
            None,
        ));
    }
    if caps.documents.is_some() {
        asks.push(Ask::new("documents", "Manage its own documents", None));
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
        let detail = match blobs.max_bytes {
            Some(max) => format!("Up to {} each.", size(max)),
            None => "Up to the engine’s file size limit.".into(),
        };
        asks.push(Ask::new("files", "Store files of its own", Some(detail)));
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
    for (unit, label) in [(1 << 30, "GiB"), (1 << 20, "MiB"), (1 << 10, "KiB")] {
        if bytes >= unit {
            if bytes.is_multiple_of(unit) {
                return format!("{} {label}", bytes / unit);
            }
            // Rounded units alone can hide an increase of even one byte.
            return format!(
                "about {:.2} {label} ({bytes} bytes)",
                bytes as f64 / unit as f64
            );
        }
    }
    if bytes == 1 {
        "1 byte".into()
    } else {
        format!("{bytes} bytes")
    }
}

fn key(manifest: &Manifest) -> String {
    format!("app-consent.v1.{}", manifest.id)
}

fn approved(store: &dyn SettingsStore, manifest: &Manifest) -> bool {
    store
        .get(crate::settings::APP, &key(manifest))
        .and_then(|value| serde_json::from_value::<Manifest>(value).ok())
        .is_some_and(|given| asks_no_more(manifest, &given))
}

fn remember(store: &dyn SettingsStore, manifest: &Manifest) {
    if let Ok(value) = serde_json::to_value(manifest) {
        store.set(crate::settings::APP, &key(manifest), value);
    }
}

/// Only the registered request goes to the engine, even when a broader
/// approval exists. Keep the checked manifest and the grant inseparable.
pub(super) struct Approved(Manifest);

impl Approved {
    pub(super) fn prior(store: &dyn SettingsStore, manifest: &Manifest) -> Option<Self> {
        approved(store, manifest).then(|| Self(manifest.clone()))
    }

    pub(super) fn allow(store: &dyn SettingsStore, manifest: &Manifest) -> Self {
        remember(store, manifest);
        Self(manifest.clone())
    }

    pub(super) fn fixture(manifest: &Manifest) -> Self {
        Self(manifest.clone())
    }

    pub(super) async fn grant(
        self,
        client: &isonomic_client::Client,
    ) -> Result<isonomic_client::AppClient, String> {
        client
            .grant(self.0)
            .await
            .map(|token| client.scoped(token))
            .map_err(|error| error.to_string())
    }
}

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
pub fn asks_no_more(manifest: &Manifest, given: &Manifest) -> bool {
    let (asked, had) = (&manifest.capabilities, &given.capabilities);
    let sql = asked.sql.as_ref().map_or(&[][..], |s| &s.schemas[..]);
    let had_sql = had.sql.as_ref().map_or(&[][..], |s| &s.schemas[..]);
    manifest.id == given.id
        && within(sql, had_sql)
        && covered(&asked.models, &had.models, models_within)
        && within(&asked.connections, &had.connections)
        && within(&asked.egress, &had.egress)
        && covered(&asked.blobs, &had.blobs, blobs_within)
        && covered(&asked.agents, &had.agents, |a, g| {
            within(&a.kits, &g.kits) && covered(&a.skills, &g.skills, |a, g| !a.save || g.save)
        })
        && covered(&asked.memory, &had.memory, |a, g| !a.user || g.user)
        && covered(&asked.agent, &had.agent, PartialEq::eq)
        && covered(&asked.wallet, &had.wallet, PartialEq::eq)
        && covered(&asked.documents, &had.documents, PartialEq::eq)
        && within(&manifest.schemas, &given.schemas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use isonomic_proto::manifest::{AgentsAccess, Capabilities, MemoryAccess, SkillsAccess};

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

    #[test]
    fn shared_memory_needs_a_separate_decision() {
        let none = manifest(Capabilities::default());
        let mut own = none.clone();
        own.capabilities.memory = Some(MemoryAccess { user: false });
        let mut shared = own.clone();
        shared.capabilities.memory = Some(MemoryAccess { user: true });
        assert_eq!(asks(&none)[0].id, "nothing");
        assert_eq!(asks(&own).len(), 1);
        assert_eq!(asks(&own)[0].id, "memory");
        assert_eq!(asks(&shared)[1].id, "shared-memory");
        assert!(!asks_no_more(&own, &none));
        assert!(!asks_no_more(&shared, &own));
        assert!(asks_no_more(&own, &shared));
        assert!(asks_no_more(&shared, &shared));
        let mut other = shared.clone();
        other.id = "com.example.other".into();
        assert!(!asks_no_more(&other, &shared));
    }

    #[test]
    fn using_skills_does_not_cover_proposing_them() {
        let mut app = manifest(Capabilities::default());
        app.capabilities.agents = Some(AgentsAccess {
            kits: vec![],
            skills: Some(SkillsAccess { save: false }),
        });
        let mut more = app.clone();
        more.capabilities.agents.as_mut().unwrap().skills = Some(SkillsAccess { save: true });
        assert!(!asks_no_more(&more, &app));
        assert!(asks_no_more(&app, &more));
        assert!(asks(&more).iter().any(|row| row.id == "save-skills"));
    }

    #[test]
    fn fractional_limits_show_the_exact_increase() {
        let mib = 1 << 20;
        assert_eq!(size(mib), "1 MiB");
        assert_eq!(size(19 * mib / 10), "about 1.90 MiB (1992294 bytes)");
        assert_ne!(size(mib + 1), size(mib + 2));
        assert_eq!(size(0), "0 bytes");
        assert_eq!(size(1), "1 byte");
    }

    #[test]
    fn saved_consent_covers_only_the_approved_app_and_scope() {
        let store = isonomic_app::MemorySettings::default();
        let mut app = manifest(Capabilities::default());
        app.capabilities.blobs = Some(BlobAccess {
            max_bytes: Some(1 << 20),
        });
        assert!(!approved(&store, &app));
        store.set(crate::settings::APP, &key(&app), serde_json::json!(true));
        assert!(!approved(&store, &app));
        remember(&store, &app);
        let mut next = app.clone();
        next.version = "0.2.0".into();
        assert!(approved(&store, &next));
        next.capabilities.blobs = None;
        assert!(approved(&store, &next));
        for limit in [Some(1_992_294), Some(1_048_577), None] {
            next.capabilities.blobs = Some(BlobAccess { max_bytes: limit });
            assert!(!approved(&store, &next));
            assert_ne!(asks(&app), asks(&next));
        }
        assert!(approved(&store, &app));
        next = app.clone();
        next.id = "com.example.other".into();
        store.set(
            crate::settings::APP,
            &key(&next),
            serde_json::to_value(&app).unwrap(),
        );
        assert!(!approved(&store, &next));
    }

    #[test]
    fn only_approved_requests_reach_the_engine() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let engine = isonomic_testkit::TestEngine::new();
            let client = engine.client_on(runtime.handle());
            let grants = || {
                engine
                    .calls()
                    .iter()
                    .filter(|call| call.method == "apps.grant")
                    .count()
            };
            let store = isonomic_app::MemorySettings::default();
            let mut app = manifest(Capabilities::default());
            app.capabilities.memory = Some(MemoryAccess { user: false });
            assert!(Approved::prior(&store, &app).is_none());
            assert_eq!(grants(), 0);
            let _client = Approved::allow(&store, &app).grant(&client).await.unwrap();
            assert_eq!(grants(), 1);
            let mut more = app.clone();
            more.capabilities.memory = Some(MemoryAccess { user: true });
            assert!(Approved::prior(&store, &more).is_none());
            assert_eq!(grants(), 1);
            let _client = Approved::prior(&store, &app)
                .unwrap()
                .grant(&client)
                .await
                .unwrap();
            assert_eq!(grants(), 2);
        });
    }
}
