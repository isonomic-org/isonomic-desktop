// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's own settings, in one place every page reads and observes.
//!
//! They are one object kept under app `isonomic`, key `settings`, each
//! field named `<page>.<name>` (for example `general.confirm_quit`). A
//! change shows at once and is then written whole, off the foreground
//! thread. A field missing or of the wrong kind takes its default; a field
//! this build does not know is kept, so an older build never erases a
//! newer one's. What the earlier sample pages kept (keys with a `|`) is
//! dropped on the first write.
//!
//! Until the engine has a settings interface (isonomic-sdk#122) the store is the
//! window's own and nothing else changes it, so there is no change to
//! follow from outside: this model is the only source while the window
//! runs.

use std::collections::BTreeSet;
use std::sync::Arc;

use futures::future::{FutureExt as _, Shared};
use futures::{Stream, StreamExt as _};
use isonomic_app::SettingsStore;
use serde_json::{Map, Value};
use ui::{App, AppContext as _, Context, Entity, EventEmitter, Task};

use super::pages::general::FILES_FOLDER;

/// Where the settings are kept.
pub const APP: &str = "isonomic";
pub const KEY: &str = "settings";

/// Fields that hold the person's own data, not a preference: Reset all
/// settings leaves them as they are.
pub const KEPT_THROUGH_RESET: &[&str] = &[
    "dictionary.words",
    super::account_sign_in::DISPLAY_NAME,
    super::account_sign_in::PICTURE,
];

/// What the model says to those who follow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelEvent {
    /// The kept settings have been read.
    Loaded,
    /// A change could not be saved: every field is back to what was last
    /// saved.
    Restored,
}

pub struct SettingsModel {
    store: Arc<dyn SettingsStore>,
    values: Map<String, Value>,
    loaded: bool,
    /// Something changed before the kept settings were read: written
    /// once they are, so what was kept is not lost.
    pending: bool,
    /// Fields put back to their defaults before the kept settings were
    /// read: what was kept for them is not taken back.
    cleared: BTreeSet<String>,
    /// Everything was put back to its defaults before the kept settings
    /// were read: none of what was kept comes back.
    cleared_all: bool,
    /// The last write. Each write waits for the one before it, so the last
    /// change is the one kept; waiting for it (`flushed`) leaves it in
    /// the chain.
    writing: Option<Shared<Task<()>>>,
    /// Why the last change could not be saved, until the next change.
    save_failed: Option<FailedSave>,
    /// How many writes have been asked for: a failure older than the
    /// latest is overtaken by it.
    issued: u64,
}

/// A failed folder choice may be retried without replaying any other
/// changes that did not reach disk. Drop it with the failure on any edit.
struct FailedSave {
    reason: String,
    folder: Option<String>,
}

/// A save that did not reach the disk, as the store says it.
pub struct SaveFailed {
    /// What the store holds again; `None` when nothing was saved.
    pub restored: Option<Value>,
    /// Why, in the system's words.
    pub reason: String,
    /// Whether no newer change has reached the store since the failure.
    /// Asked once every change so far has been handed to the store.
    pub still_current: Box<dyn Fn() -> bool + Send>,
}

impl EventEmitter<ModelEvent> for SettingsModel {}

impl SettingsModel {
    /// The settings `store` has kept, read off the foreground thread.
    pub fn new(store: Arc<dyn SettingsStore>, cx: &mut Context<Self>) -> Self {
        let read = {
            let store = Arc::clone(&store);
            cx.background_spawn(async move { store.get(APP, KEY) })
        };
        cx.spawn(async move |model, cx| {
            let kept = read.await;
            let _ = model.update(cx, |model, cx| {
                model.take_kept(kept);
                if std::mem::take(&mut model.pending) {
                    model.write(cx);
                }
                cx.emit(ModelEvent::Loaded);
                cx.notify();
            });
        })
        .detach();
        Self {
            store,
            values: Map::new(),
            loaded: false,
            pending: false,
            cleared: BTreeSet::new(),
            cleared_all: false,
            writing: None,
            save_failed: None,
            issued: 0,
        }
    }

    /// Whether the kept settings have been read.
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Put what was kept under what was changed before it arrived.
    /// A field put back to its default before now is written only when
    /// something was kept for it.
    fn take_kept(&mut self, kept: Option<Value>) {
        self.loaded = true;
        let cleared = std::mem::take(&mut self.cleared);
        let cleared_all = std::mem::take(&mut self.cleared_all);
        let Some(Value::Object(kept)) = kept else {
            return;
        };
        if cleared_all {
            self.pending = true;
            for field in KEPT_THROUGH_RESET {
                if let Some(value) = kept.get(*field) {
                    self.values
                        .entry(field.to_string())
                        .or_insert_with(|| value.clone());
                }
            }
            return;
        }
        for (field, value) in kept {
            if cleared.contains(&field) {
                self.pending = true;
                continue;
            }
            if is_sample(&field) {
                continue;
            }
            self.values.entry(field).or_insert(value);
        }
    }

    /// The field `field`, as kept, or `None` when it is not set.
    pub fn value(&self, field: &str) -> Option<&Value> {
        self.values.get(field)
    }

    /// A switch: what is kept, or `default` when nothing usable is.
    pub fn flag(&self, field: &str, default: bool) -> bool {
        self.value(field)
            .and_then(Value::as_bool)
            .unwrap_or(default)
    }

    /// A choice or a line of text: what is kept, or `default`.
    pub fn text<'a>(&'a self, field: &str, default: &'a str) -> &'a str {
        self.value(field).and_then(Value::as_str).unwrap_or(default)
    }

    /// A number: what is kept, or `default`.
    pub fn number(&self, field: &str, default: f64) -> f64 {
        self.value(field).and_then(Value::as_f64).unwrap_or(default)
    }

    /// Change `field` now and keep it.
    pub fn set(&mut self, field: &str, value: Value, cx: &mut Context<Self>) {
        if self.values.get(field) == Some(&value) {
            return;
        }
        self.cleared.remove(field);
        self.save_failed = None;
        self.values.insert(field.to_string(), value);
        self.write(cx);
    }

    /// Put every field named in `fields` back to its default, through the
    /// same path as a change.
    /// Before the kept settings are read, the reset is remembered, so
    /// what was kept for those fields does not come back.
    pub fn reset(&mut self, fields: &[&str], cx: &mut Context<Self>) {
        let before = self.values.len();
        self.save_failed = None;
        self.values
            .retain(|field, _| !fields.contains(&field.as_str()));
        if !self.loaded {
            // Written once the kept settings are read, and only if
            // something kept or changed is put back.
            self.cleared
                .extend(fields.iter().map(|field| field.to_string()));
        }
        if self.values.len() != before {
            self.write(cx);
        } else {
            cx.notify();
        }
    }

    /// Put every field back to its default: what the window keeps is
    /// emptied, whatever build wrote it, except the person's own data
    /// (`KEPT_THROUGH_RESET`).
    pub fn reset_all(&mut self, cx: &mut Context<Self>) {
        self.values
            .retain(|field, _| KEPT_THROUGH_RESET.contains(&field.as_str()));
        self.cleared.clear();
        self.save_failed = None;
        if !self.loaded {
            self.cleared_all = true;
        }
        self.write(cx);
    }

    /// Show the change, then write the whole object off the foreground
    /// thread, after the write before it; before the kept settings are
    /// read, once they are.
    fn write(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.issued += 1;
        if !self.loaded {
            self.pending = true;
            return;
        }
        let kept = Value::Object(self.values.clone());
        let store = Arc::clone(&self.store);
        let before = self.writing.take();
        let write = cx.background_spawn(async move {
            if let Some(before) = before {
                before.await;
            }
            store.set(APP, KEY, kept);
        });
        self.writing = Some(write.shared());
    }

    /// Wait until every change so far is written. The writes go on in
    /// order whether or not this is awaited.
    pub fn flushed(&self) -> impl std::future::Future<Output = ()> + use<> {
        let last = self.writing.clone();
        async move {
            if let Some(last) = last {
                last.await;
            }
        }
    }
}

impl SettingsModel {
    /// A change did not reach the disk: show what was last saved,
    /// `restored` (the store's value, `None` when nothing was), and why,
    /// in the system's words. Nothing is written: the store already
    /// holds `restored`. The reason shows until the next change.
    pub fn write_failed(
        &mut self,
        restored: Option<Value>,
        reason: String,
        cx: &mut Context<Self>,
    ) {
        let previous = std::mem::take(&mut self.values);
        self.values = match restored {
            Some(Value::Object(kept)) => kept
                .into_iter()
                .filter(|(field, _)| !is_sample(field))
                .collect(),
            _ => Map::new(),
        };
        let folder = previous
            .get(FILES_FOLDER)
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty() && *path != self.text(FILES_FOLDER, ""))
            .map(str::to_owned);
        self.save_failed = Some(FailedSave { reason, folder });
        cx.emit(ModelEvent::Restored);
        cx.notify();
    }

    /// Why the last change could not be saved, if it could not.
    pub fn save_failed(&self) -> Option<&str> {
        self.save_failed
            .as_ref()
            .map(|failed| failed.reason.as_str())
    }

    /// Only a changed folder is eligible, never an unrelated failure or a reset.
    pub(super) fn failed_folder(&self) -> Option<&str> {
        self.save_failed.as_ref()?.folder.as_deref()
    }
}

/// Show on `model` each of `failures` that no newer change has overtaken:
/// one is shown only once every change made before it was seen has
/// reached the store, and only if none has been made or reached the store
/// since. A newer change is written whole, and is saved or fails on its
/// own.
pub fn follow_failures(
    model: Entity<SettingsModel>,
    failures: impl Stream<Item = SaveFailed> + 'static,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let mut failures = std::pin::pin!(failures);
        while let Some(failed) = failures.next().await {
            let (flushed, issued) = model.read_with(cx, |model, _| (model.flushed(), model.issued));
            flushed.await;
            model.update(cx, |model, cx| {
                if model.issued == issued && (failed.still_current)() {
                    model.write_failed(failed.restored, failed.reason, cx);
                }
            });
        }
    })
    .detach();
}

/// A key the earlier sample pages kept: `page|row`, `page|row|index`.
fn is_sample(field: &str) -> bool {
    field.contains('|')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_keys_are_dropped_and_unknown_fields_kept() {
        assert!(is_sample("general|confirm-quit"));
        assert!(is_sample("appearance|accent|2"));
        assert!(!is_sample("general.confirm_quit"));
        assert!(!is_sample("later.field_of_a_newer_build"));
    }
}
