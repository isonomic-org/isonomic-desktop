// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The engine a story runs against: it holds what the story's fixture says
//! and changes it as the calls ask, so adding a provider lists it and
//! removing a model frees it. Calls carry the names they have on the wire.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use futures::channel::mpsc;
use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::StreamExt as _;
use isonomic_client::{ConnectionStates, Live};
use isonomic_proto::connections::{AddConnection, Connection, ConnectionTool};
use isonomic_proto::identity::{Identity, KitRestore, KitRestored, KitStatus, RecoveryKit};
use isonomic_proto::models::{CatalogueEntry, DownloadProgress};
use isonomic_proto::permissions::{GrantPermission, Permissions, Revocable};
use isonomic_proto::providers::{AddProvider, ModelProvider};
use isonomic_proto::usage::ModelUsage;
use isonomic_proto::HardwareProfile;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use shell::logs::LogSource;
use shell::settings::engine::{Answer, SettingsEngine, NEEDS_UPDATE};
use tokio::sync::watch;

use crate::script::{Script, TOO_OLD};
use crate::story::only;

/// The calls that only read: what a page may ask by being shown.
pub const READS: &[&str] = &[
    "identity.get",
    "identity.kit_status",
    "models.catalogue",
    "models.providers",
    "models.remote_state",
    "models.usage",
    "system.profile",
    "connections.list",
    "connections.tools",
    "permissions.list",
    "system.logs",
];

/// The calls an engine of an earlier version may not know.
pub const OPTIONAL: &[&str] = &[
    "identity.get",
    "identity.kit_export",
    "identity.kit_saved",
    "identity.kit_restore",
    "models.catalogue",
    "models.download",
    "models.download_cancel",
    "models.remove",
    "models.providers",
    "models.remote",
    "models.remote_state",
    "models.provider_add",
    "models.provider_remove",
    "models.provider_test",
    "models.usage",
    "system.profile",
    "connections.list",
    "connections.add",
    "connections.sign_in",
    "connections.remove",
    "connections.tools",
    "permissions.list",
    "permissions.grant",
    "permissions.revoke",
];

/// What a fixture says an engine holds.
const HOLDS: &[&str] = &[
    "added_state",
    "aggregate",
    "can_delete_all_data",
    "connected",
    "connections",
    "identity",
    "kit",
    "kit_status",
    "log",
    "models",
    "permissions",
    "profile",
    "providers",
    "remote",
    "services",
    "sign_in_url",
    "tools",
    "usage",
    "version",
    "words",
];

/// Refuse anything in `has` that an engine does not hold.
pub fn holds(has: &Value) -> Result<(), String> {
    only(has, "engine", HOLDS)
}

type Events = mpsc::UnboundedSender<Result<DownloadProgress, String>>;

pub struct Engine {
    pub script: Script,
    /// What the engine holds, as the fixture writes it.
    has: Arc<Mutex<Value>>,
    live: watch::Sender<Live>,
    changes: watch::Sender<ConnectionStates>,
    downloads: Arc<Mutex<HashMap<String, Events>>>,
}

fn read<T: DeserializeOwned>(value: &Value, what: &str) -> Result<T, String> {
    serde_json::from_value(value.clone()).map_err(|e| format!("the fixture's {what}: {e}"))
}

impl Engine {
    /// An engine holding `has`, reachable unless it says `connected: false`.
    pub fn new(has: Value) -> Result<Arc<Self>, String> {
        holds(&has)?;
        let engine = Self {
            script: Script::default(),
            has: Arc::new(Mutex::new(has)),
            live: watch::channel(Live::default()).0,
            changes: watch::channel(BTreeMap::new()).0,
            downloads: Arc::default(),
        };
        let connected = engine.get("connected").as_bool().unwrap_or(true);
        engine.connect(connected)?;
        Ok(Arc::new(engine))
    }

    pub fn get(&self, key: &str) -> Value {
        self.has.lock().unwrap()[key].clone()
    }

    /// Put `value` in the place of what the engine holds under `key`.
    pub fn set(&self, key: &str, value: Value) {
        self.has.lock().unwrap()[key] = value;
    }

    /// Say whether the engine is reachable, with its services as they are.
    pub fn connect(&self, connected: bool) -> Result<(), String> {
        let services = self.get("services");
        let system = match (&services, connected) {
            (Value::Array(list), true) => {
                let system = json!({
                    "aggregate": self.get("aggregate").as_str().unwrap_or("healthy"),
                    "services": list,
                    "cold_start_ms": 900,
                });
                Some(read(&system, "services")?)
            }
            _ => None,
        };
        let engine = self.get("version").as_str().map(str::to_string);
        self.live.send_replace(Live {
            connected,
            engine: engine.filter(|_| connected),
            system,
            ..Live::default()
        });
        Ok(())
    }

    /// One event of `model`'s running download; one with an outcome ends it.
    pub fn download_event(&self, model: &str, event: Value) -> Result<(), String> {
        let mut downloads = self.downloads.lock().unwrap();
        let send = downloads
            .get(model)
            .ok_or_else(|| format!("{model} is not being downloaded"))?;
        // The stream itself breaks: the connection to the engine is gone.
        if let Some(words) = event["lost"].as_str() {
            let _ = send.unbounded_send(Err(words.to_string()));
            downloads.remove(model);
            self.change("models", model, "state", json!("not_installed"));
            return Ok(());
        }
        let mut whole = json!({"model": model, "received_bytes": 0});
        for (key, value) in event.as_object().into_iter().flatten() {
            whole[key] = value.clone();
        }
        let ended = whole["outcome"].as_str().map(str::to_string);
        let progress = read(&whole, "download event")?;
        let _ = send.unbounded_send(Ok(progress));
        if let Some(outcome) = ended {
            downloads.remove(model);
            let state = match outcome.as_str() {
                "installed" => "stopped",
                _ => "not_installed",
            };
            self.change("models", model, "state", json!(state));
        }
        Ok(())
    }

    /// `connection` changed: listed so from now on, and told as an event.
    pub fn connection_event(&self, id: &str, change: &Value) -> Result<(), String> {
        for (key, value) in change.as_object().into_iter().flatten() {
            self.change("connections", id, key, value.clone());
        }
        let now = self.item("connections", id);
        let connection: Connection = read(&now.ok_or(format!("no connection {id}"))?, id)?;
        self.changes.send_modify(|all| {
            all.insert(id.to_string(), connection);
        });
        Ok(())
    }

    fn item(&self, list: &str, id: &str) -> Option<Value> {
        let has = self.has.lock().unwrap();
        let found = has[list].as_array()?.iter().find(|item| item["id"] == id);
        found.cloned()
    }

    fn change(&self, list: &str, id: &str, key: &str, value: Value) {
        let mut has = self.has.lock().unwrap();
        for item in has[list].as_array_mut().into_iter().flatten() {
            if item["id"] == id {
                item[key] = value.clone();
            }
        }
    }

    /// Answer the call `name` with what `act` makes of what is held.
    fn call<T: DeserializeOwned + Send + 'static>(
        &self,
        name: &'static str,
        with: Value,
        act: impl FnOnce(&mut Value) -> Result<Value, String> + Send + 'static,
    ) -> Answer<T> {
        let has = Arc::clone(&self.has);
        self.script.answer(name, with, move || {
            let answer = act(&mut has.lock().unwrap())?;
            read(&answer, name)
        })
    }

    fn list<T: DeserializeOwned + Send + 'static>(
        &self,
        name: &'static str,
        key: &'static str,
    ) -> Answer<Vec<T>> {
        self.call(name, Value::Null, move |has| match &has[key] {
            Value::Null => Ok(json!([])),
            list => Ok(list.clone()),
        })
    }

    fn drop_from(
        &self,
        name: &'static str,
        list: &'static str,
        with: Value,
        id: &str,
    ) -> Answer<()> {
        let id = id.to_string();
        self.call(name, with, move |has| {
            let items = has[list].as_array_mut().ok_or("nothing is listed")?;
            items.retain(|item| item["id"] != id.as_str());
            Ok(Value::Null)
        })
    }
}

/// An id from a name, as the engine mints one.
fn minted(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

impl SettingsEngine for Engine {
    fn live(&self) -> watch::Receiver<Live> {
        self.live.subscribe()
    }

    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        self.call("identity.kit_status", Value::Null, |has| {
            let held = &has["kit_status"];
            Ok(json!({"saved_at": held["saved_at"], "exported_at": held["exported_at"]}))
        })
    }

    fn identity(&self) -> Answer<Identity> {
        self.call("identity.get", Value::Null, |has| {
            Ok(json!({"id": has["identity"], "created": false}))
        })
    }

    fn kit_export(&self) -> Answer<RecoveryKit> {
        self.call("identity.kit_export", Value::Null, |has| {
            has["kit_status"]["exported_at"] = json!(1_796_255_000);
            Ok(json!({"id": has["identity"], "words": has["words"], "kit": has["kit"]}))
        })
    }

    fn kit_saved(&self) -> Answer<()> {
        self.call("identity.kit_saved", Value::Null, |has| {
            has["kit_status"]["saved_at"] = json!(1_796_256_000);
            Ok(Value::Null)
        })
    }

    fn kit_restore(&self, restore: KitRestore) -> Answer<KitRestored> {
        let with = serde_json::to_value(&restore).unwrap_or_default();
        self.call("identity.kit_restore", with, |has| {
            Ok(json!({
                "id": "restored-id-0001", "words": has["words"], "kit": has["kit"],
                "kit_made": 1_796_000_000, "note": "The old kit no longer works.",
            }))
        })
    }

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        self.call("system.shutdown", Value::Null, |_| Ok(Value::Null))
    }

    /// A fixture that says nothing of it has an engine without the calls.
    fn remote(&self) -> Answer<bool> {
        self.call("models.remote_state", Value::Null, |has| {
            has["remote"]
                .as_bool()
                .map(Value::Bool)
                .ok_or(NEEDS_UPDATE.into())
        })
    }

    fn set_remote(&self, on: bool) -> Answer<()> {
        self.call("models.remote", json!({"on": on}), move |has| {
            has["remote"] = json!(on);
            Ok(Value::Null)
        })
    }

    fn catalogue(&self) -> Answer<Vec<CatalogueEntry>> {
        self.list("models.catalogue", "models")
    }

    fn download(&self, model: &str) -> BoxStream<'static, Result<DownloadProgress, String>> {
        let (events, stream) = mpsc::unbounded();
        self.downloads
            .lock()
            .unwrap()
            .insert(model.to_string(), events);
        let id = model.to_string();
        let started: Answer<()> =
            self.call("models.download", json!({"model": model}), move |has| {
                for item in has["models"].as_array_mut().into_iter().flatten() {
                    if item["id"] == id.as_str() {
                        item["state"] = json!("downloading");
                    }
                }
                Ok(Value::Null)
            });
        futures::stream::once(started)
            .flat_map(move |started| match started {
                Ok(()) => futures::stream::empty().boxed(),
                Err(words) => futures::stream::once(async move { Err(words) }).boxed(),
            })
            .chain(stream)
            .boxed()
    }

    fn cancel_download(&self, model: &str) -> Answer<()> {
        let id = model.to_string();
        let downloads = Arc::clone(&self.downloads);
        self.call(
            "models.download_cancel",
            json!({"model": model}),
            move |has| {
                for item in has["models"].as_array_mut().into_iter().flatten() {
                    if item["id"] == id.as_str() {
                        item["state"] = json!("not_installed");
                    }
                }
                let last = json!({"model": id, "received_bytes": 0, "outcome": "cancelled"});
                if let Some(events) = downloads.lock().unwrap().remove(&id) {
                    let _ = events.unbounded_send(Ok(read(&last, "cancel")?));
                }
                Ok(Value::Null)
            },
        )
    }

    fn remove_model(&self, model: &str) -> Answer<()> {
        let id = model.to_string();
        self.call("models.remove", json!({"id": model}), move |has| {
            for item in has["models"].as_array_mut().into_iter().flatten() {
                if item["id"] == id.as_str() {
                    item["state"] = json!("not_installed");
                }
            }
            Ok(Value::Null)
        })
    }

    fn profile(&self) -> Answer<HardwareProfile> {
        self.call("system.profile", Value::Null, |has| match &has["profile"] {
            Value::Null => Err(TOO_OLD.into()),
            profile => Ok(profile.clone()),
        })
    }

    fn providers(&self) -> Answer<Vec<ModelProvider>> {
        self.list("models.providers", "providers")
    }

    fn add_provider(&self, add: AddProvider) -> Answer<ModelProvider> {
        let with = serde_json::to_value(&add).unwrap_or_default();
        self.call("models.provider_add", with.clone(), move |has| {
            let made = json!({
                "id": minted(&add.name), "name": with["name"], "key": with["key"],
                "format": with["format"], "url": with["url"], "state": "ready", "models": 3,
            });
            push(has, "providers", made)
        })
    }

    fn remove_provider(&self, id: &str) -> Answer<()> {
        self.drop_from("models.provider_remove", "providers", json!({"id": id}), id)
    }

    /// The provider as the fixture holds it: a failed one fails again.
    fn test_provider(&self, id: &str) -> Answer<ModelProvider> {
        let id = id.to_string();
        self.call("models.provider_test", json!({"id": id}), move |has| {
            let listed = has["providers"].as_array().into_iter().flatten();
            let found = listed.into_iter().find(|p| p["id"] == id.as_str());
            found.cloned().ok_or("provider_not_found".into())
        })
    }

    fn usage(&self) -> Answer<Vec<ModelUsage>> {
        self.list("models.usage", "usage")
    }

    fn connections(&self) -> Answer<Vec<Connection>> {
        self.list("connections.list", "connections")
    }

    fn connection_changes(&self) -> Option<watch::Receiver<ConnectionStates>> {
        Some(self.changes.subscribe())
    }

    fn add_connection(&self, add: AddConnection) -> Answer<Connection> {
        let with = serde_json::to_value(&add).unwrap_or_default();
        self.call("connections.add", with.clone(), move |has| {
            let state = match (&has["added_state"], with["secret"].is_string()) {
                (Value::String(state), _) => state.clone(),
                (_, true) => "ready".to_string(),
                _ => "needs_sign_in".to_string(),
            };
            let made = json!({
                "id": minted(&add.name), "name": with["name"], "key": with["key"],
                "server": with["server"], "state": state, "tools": 0,
            });
            push(has, "connections", made)
        })
    }

    fn sign_in(&self, id: &str) -> Answer<String> {
        self.call("connections.sign_in", json!({"id": id}), |has| {
            Ok(has["sign_in_url"].clone())
        })
    }

    fn remove_connection(&self, id: &str) -> Answer<()> {
        self.drop_from("connections.remove", "connections", json!({"id": id}), id)
    }

    fn tools(&self, id: &str) -> Answer<Vec<ConnectionTool>> {
        let id = id.to_string();
        self.call(
            "connections.tools",
            json!({"id": id}),
            move |has| match &has["tools"][id.as_str()] {
                Value::Null => Ok(json!([])),
                tools => Ok(tools.clone()),
            },
        )
    }

    fn app_permissions(&self, app: &str) -> Answer<Permissions> {
        let app = app.to_string();
        self.call("permissions.list", json!({"app": app}), move |has| {
            Ok(held(has, &app).clone())
        })
    }

    fn grant(&self, grant: GrantPermission) -> Answer<Permissions> {
        let with = serde_json::to_value(&grant).unwrap_or_default();
        self.call("permissions.grant", with.clone(), move |has| {
            let app = with["app"].as_str().unwrap_or_default().to_string();
            let held = held(has, &app);
            if let Some(folder) = with["grant"]["folder"].as_object() {
                let path = folder["path"].as_str().unwrap_or_default();
                let name = path.rsplit('/').next().unwrap_or(path);
                let made = json!({
                    "id": minted(name), "name": name, "path": path,
                    "access": folder["access"], "reachable": true,
                });
                push(held, "folders", made)?;
            }
            if let Some(kit) = with["grant"]["kit"].as_str() {
                set_kit(held, kit, "on");
            }
            Ok(held.clone())
        })
    }

    fn revoke(&self, app: &str, permission: Revocable) -> Answer<()> {
        let app = app.to_string();
        let which = serde_json::to_value(&permission).unwrap_or_default();
        let with = json!({"app": app, "permission": which});
        self.call("permissions.revoke", with, move |has| {
            let held = held(has, &app);
            if let Some(kit) = which["kit"].as_str() {
                set_kit(held, kit, "off");
            }
            for (key, list) in [("folder", "folders"), ("approval", "approvals")] {
                if let (Some(id), Some(items)) = (which[key].as_str(), held[list].as_array_mut()) {
                    items.retain(|item| item["id"] != id);
                }
            }
            Ok(Value::Null)
        })
    }

    fn can_delete_all_data(&self) -> bool {
        self.get("can_delete_all_data").as_bool().unwrap_or(false)
    }

    fn delete_all_data(&self) -> Answer<()> {
        self.call("system.delete_all_data", Value::Null, |_| Ok(Value::Null))
    }
}

fn push(has: &mut Value, list: &str, made: Value) -> Result<Value, String> {
    if has[list].is_null() {
        has[list] = json!([]);
    }
    let items = has[list].as_array_mut().ok_or("not a list")?;
    items.push(made.clone());
    Ok(made)
}

/// What `app` holds, made empty where the fixture says nothing.
fn held<'a>(has: &'a mut Value, app: &str) -> &'a mut Value {
    let held = &mut has["permissions"][app];
    if held.is_null() {
        *held = json!({});
    }
    held["app"] = json!(app);
    held
}

fn set_kit(held: &mut Value, kit: &str, state: &str) {
    if held["kits"].is_null() {
        held["kits"] = json!([]);
    }
    let Some(kits) = held["kits"].as_array_mut() else {
        return;
    };
    kits.retain(|item| item["kit"] != kit);
    kits.push(json!({"kit": kit, "state": state}));
}

impl LogSource for Engine {
    fn last_lines(&self, service: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        self.call(
            "system.logs",
            json!({"service": service}),
            |has| match &has["log"] {
                Value::Null => Ok(json!([])),
                lines => Ok(lines.clone()),
            },
        )
    }

    fn retry(&self, service: &str) -> BoxFuture<'static, Result<(), String>> {
        self.call("system.retry", json!({"service": service}), |_| {
            Ok(Value::Null)
        })
    }
}
