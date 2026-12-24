// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the search box remembers: what was opened last, and what this
//! person tends to choose. Only keys and times: no title, and no text that
//! was typed.
//!
//! It is one record behind a [`SearchStore`]. The shell never says where
//! that is, so the record can move by handing the shell another store.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use find::{Habits, ItemKey, Millis, Query};
use isonomic_app::SettingsStore;
use serde_json::{json, Value};
use ui::{Context, Task};

use super::sources;
use crate::Shell;

/// How many things opened last are kept.
const MOST: usize = 50;
/// A change is saved this long after the last one.
const SAVE_AFTER: Duration = Duration::from_secs(2);
/// The record's form. A record of another form is left unread.
const VERSION: u64 = 1;

/// Keeps what the search box remembers between runs.
pub trait SearchStore: 'static {
    fn load(&self) -> Option<Value>;
    fn save(&self, value: &Value);
}

/// The record in the window's own settings, under a key of its own.
pub struct SettingsSearch(pub Arc<dyn SettingsStore>);

/// The key the record is kept under.
pub const SEARCH_KEY: &str = "search";

impl SearchStore for SettingsSearch {
    fn load(&self) -> Option<Value> {
        self.0.get(crate::settings::APP, SEARCH_KEY)
    }

    fn save(&self, value: &Value) {
        self.0.set(crate::settings::APP, SEARCH_KEY, value.clone());
    }
}

pub(super) struct Memory {
    store: Option<Arc<dyn SearchStore>>,
    pub habits: Habits,
    /// Newest first, with when each was opened.
    recent: Vec<(ItemKey, Millis)>,
    /// The save to come. Another change puts it off.
    saving: Option<Task<()>>,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            store: None,
            habits: new_habits(),
            recent: Vec::new(),
            saving: None,
        }
    }
}

/// None yet, under a key of this person's own.
fn new_habits() -> Habits {
    let mut key = [0; 32];
    if let Err(error) = getrandom::fill(&mut key) {
        reports::log::line(&format!("no random key for the search box: {error}"));
    }
    Habits::new(key)
}

pub(super) fn now() -> Millis {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as Millis)
}

impl Memory {
    /// The keys of what was opened last, newest first.
    pub fn recent(&self) -> Vec<ItemKey> {
        self.recent.iter().map(|(key, _)| key.clone()).collect()
    }

    fn opened(&mut self, key: ItemKey, now: Millis) {
        self.recent.retain(|(other, _)| *other != key);
        self.recent.insert(0, (key, now));
        self.recent.truncate(MOST);
    }

    fn to_value(&self) -> Value {
        let recent = self.recent.iter();
        json!({
            "version": VERSION,
            "recent": recent
                .map(|(key, at)| json!([key.source, key.id, at]))
                .collect::<Vec<_>>(),
            "habits": self.habits.to_value(),
        })
    }

    /// Take up what `value` holds. What can't be read is left out.
    fn read(&mut self, value: &Value) {
        if value.get("version").and_then(Value::as_u64) != Some(VERSION) {
            return;
        }
        if let Some(habits) = value.get("habits").and_then(Habits::from_value) {
            self.habits = habits;
        }
        let recent = value.get("recent").and_then(Value::as_array);
        let read = |one: &Value| {
            let key = ItemKey::new(one.get(0)?.as_str()?, one.get(1)?.as_str()?);
            Some((key, one.get(2)?.as_i64()?))
        };
        self.recent.clear();
        for (key, at) in recent.into_iter().flatten().filter_map(read) {
            if self.recent.len() < MOST && self.recent.iter().all(|(other, _)| *other != key) {
                self.recent.push((key, at));
            }
        }
    }
}

impl Shell {
    /// Remember what `store` has, and keep it there from now on.
    pub fn keep_search_in(&mut self, store: Arc<dyn SearchStore>) {
        if let Some(value) = store.load() {
            self.finder.memory.read(&value);
        }
        self.finder.memory.store = Some(store);
    }

    /// Note that what `key` names was opened, here or outside the box.
    pub(crate) fn note_opened(&mut self, key: ItemKey, cx: &mut Context<Self>) {
        self.finder.memory.opened(sources::whole(key), now());
        self.save_search_soon(cx);
    }

    /// Note that `key` was chosen in the box for `query`.
    pub(super) fn note_chosen(&mut self, query: &Query, key: &ItemKey, cx: &mut Context<Self>) {
        self.finder.memory.habits.choose(query, key, now());
        self.save_search_soon(cx);
    }

    /// Forget that `key` was opened.
    pub(super) fn forget_opened(&mut self, key: &ItemKey, cx: &mut Context<Self>) {
        self.finder.memory.recent.retain(|(other, _)| other != key);
        self.save_search_soon(cx);
    }

    /// Forget everything that was opened. Saved at once.
    pub fn forget_recent(&mut self) {
        self.finder.memory.recent.clear();
        self.finder.place_changes();
        self.save_search();
    }

    /// Forget what this person tends to choose. Saved at once.
    pub fn forget_habits(&mut self) {
        self.finder.memory.habits = new_habits();
        self.save_search();
    }

    fn save_search_soon(&mut self, cx: &mut Context<Self>) {
        if self.finder.memory.store.is_none() {
            return;
        }
        self.finder.memory.saving = Some(cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            let _ = shell.update(cx, |shell, _| shell.save_search());
        }));
    }

    /// Save a change still to be saved: before quitting.
    pub fn flush_search(&mut self) {
        if self.finder.memory.saving.is_some() {
            self.save_search();
        }
    }

    fn save_search(&mut self) {
        let memory = &mut self.finder.memory;
        memory.saving = None;
        if let Some(store) = &memory.store {
            store.save(&memory.to_value());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_fifty_are_kept_and_read_back() {
        let mut memory = Memory::default();
        for at in 0..60 {
            memory.opened(ItemKey::new("app", format!("a{at}")), at);
        }
        memory.opened(ItemKey::new("app", "a20"), 60);
        let recent = memory.recent();
        assert_eq!(recent.len(), MOST);
        assert_eq!(
            (recent[0].id.as_str(), recent[1].id.as_str()),
            ("a20", "a59")
        );
        let mut again = Memory::default();
        again.read(&memory.to_value());
        assert_eq!(again.recent, memory.recent);
        assert_eq!(again.habits, memory.habits);
    }

    #[test]
    fn what_cannot_be_read_is_left_out() {
        let mut memory = Memory::default();
        memory.read(&json!({
            "version": 1,
            "recent": [["app", "docs", 5], ["app"], 7, ["app", "chat", "now"], ["app", "docs", 3]],
        }));
        assert_eq!(memory.recent(), [ItemKey::new("app", "docs")]);
        memory.read(&json!({ "version": 2, "recent": [] }));
        assert_eq!(memory.recent().len(), 1);
    }
}
