// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! App settings kept in the Capsule until the engine stores settings.
//!
//! One JSON object per app, at `settings/apps/<app id>.json`. Everything is
//! read once at launch, before the event loop. After that, reads come from
//! memory and each change is written by a background thread, so an app
//! changing a setting never waits on the disk. A write goes to a temporary
//! file that is flushed to the disk and then renamed over the old one, so a
//! crash or a power cut leaves the old settings or the new ones, never half
//! of either.
//!
//! A write that fails with an unsaved change to the one watched setting
//! (the window's own), and no newer change to it made since, puts that
//! setting back as it is on the disk and says so on
//! [`FileSettings::failures`], so the window can show the reason and the
//! old values. Every other setting is left as it is, logged, and tried
//! again with its app's next change. A change made with [`FileSettings::keep`]
//! is answered: kept, or put back with the reason.
//! [`FileSettings::wait_written`] waits, for a
//! bounded time, until every change so far has been tried: for quitting.

use std::collections::HashMap;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use futures::channel::oneshot;
use serde_json::{Map, Value};

/// Where app settings live, inside the Capsule.
pub const APPS_DIR: &str = "settings/apps";

type Values = HashMap<String, Map<String, Value>>;

/// What is kept in memory: each app's settings, and how many changes each
/// setting has had since launch.
#[derive(Default)]
struct Kept {
    values: Values,
    /// Changes to each (app, key) since launch.
    changes: HashMap<(String, String), u64>,
    /// The setting whose failed writes are put back and said
    /// ([`FileSettings::failures`]).
    watched: Option<(String, String)>,
}

/// A write that did not reach the disk. The app's settings in memory were
/// put back to what the disk holds, which is `restored`.
#[derive(Debug, Clone, PartialEq)]
pub struct WriteFailed {
    pub app: String,
    /// Why, in the system's words.
    pub reason: String,
    pub restored: Map<String, Value>,
    /// The watched setting's change count ([`FileSettings::changes`])
    /// when it was put back: a later count means a newer change has
    /// been made since, which is saved or fails on its own.
    pub changes: u64,
}

/// A change whose maker waits for the answer: its key, the key's change
/// count once it was made, and where the answer goes.
struct Asked {
    key: String,
    changes: u64,
    answer: oneshot::Sender<Result<(), String>>,
}

/// Changes sent to the writer and not yet tried.
#[derive(Default)]
struct Pending {
    count: Mutex<usize>,
    done: Condvar,
}

/// Settings for every app, persisted in the Capsule.
pub struct FileSettings {
    kept: Arc<Mutex<Kept>>,
    writes: Mutex<mpsc::Sender<(String, Option<Asked>)>>,
    pending: Arc<Pending>,
    failures: Mutex<Option<UnboundedReceiver<WriteFailed>>>,
}

/// An app id that is safe as a file name: lowercase letters, digits, dots
/// and dashes, as in `com.isonomic.chat`.
fn file_name(app: &str) -> Option<String> {
    let safe = !app.is_empty()
        && !app.starts_with('.')
        && app
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-');
    safe.then(|| format!("{app}.json"))
}

fn load(dir: &Path) -> io::Result<Values> {
    let mut values = Values::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(values),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let path = entry?.path();
        let Some(app) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(app) = app.strip_suffix(".json") else {
            continue;
        };
        if file_name(app).is_none() {
            continue;
        }
        // A file that does not parse is left alone and read as empty, so
        // one bad file never stops the window.
        let text = std::fs::read_to_string(&path)?;
        if let Ok(Value::Object(map)) = serde_json::from_str(&text) {
            values.insert(app.to_string(), map);
        }
    }
    Ok(values)
}

fn write(dir: &Path, app: &str, map: &Map<String, Value>) -> io::Result<()> {
    let Some(name) = file_name(app) else {
        return Ok(());
    };
    std::fs::create_dir_all(dir)?;
    let target = dir.join(&name);
    let temporary = dir.join(format!(".{name}.tmp"));
    let text = serde_json::to_string_pretty(map).map_err(io::Error::other)?;
    let written = (|| {
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, &target)
    })();
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    // The new file is in place: a folder that cannot be flushed is said,
    // not counted as a failed save.
    if let Err(error) = sync_dir(dir) {
        eprintln!("[isonomic-desktop] settings folder not flushed: {error}");
    }
    Ok(())
}

/// Make a rename in `dir` survive a power cut.
#[cfg(unix)]
fn sync_dir(dir: &Path) -> io::Result<()> {
    std::fs::File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

/// The writer's loop: write each app's settings as asked. On a failure of
/// the watched app's settings, with no newer change made since they were
/// taken, put them back to what the disk holds and say so; a newer change
/// is written whole after this one and is saved or fails on its own.
fn writer(
    dir: &Path,
    mut on_disk: Values,
    kept: &Mutex<Kept>,
    asked: &mpsc::Receiver<(String, Option<Asked>)>,
    pending: &Pending,
    failed: &UnboundedSender<WriteFailed>,
) {
    while let Ok((app, waiting)) = asked.recv() {
        let taken = kept.lock().unwrap();
        let map = taken.values.get(&app).cloned().unwrap_or_default();
        let watched = taken.watched.clone().filter(|(of, _)| *of == app);
        let changes = watched
            .as_ref()
            .map(|it| taken.changes.get(it).copied().unwrap_or(0));
        drop(taken);
        match write(dir, &app, &map) {
            Ok(()) => {
                on_disk.insert(app, map);
                if let Some(asked) = waiting {
                    let _ = asked.answer.send(Ok(()));
                }
            }
            Err(error) => {
                eprintln!("[isonomic-desktop] app settings for {app} not saved: {error}");
                if let Some(asked) = waiting {
                    let restored = on_disk.get(&app).cloned().unwrap_or_default();
                    // As it is on the disk already: nothing was lost.
                    let same = map.get(&asked.key) == restored.get(&asked.key);
                    let of = (app.clone(), asked.key);
                    put_back(kept, &of, asked.changes, &map, &restored);
                    let answer = if same { Ok(()) } else { Err(error.to_string()) };
                    let _ = asked.answer.send(answer);
                }
                if let (Some(watched), Some(changes)) = (watched, changes) {
                    let restored = on_disk.get(&app).cloned().unwrap_or_default();
                    if put_back(kept, &watched, changes, &map, &restored) {
                        let _ = failed.unbounded_send(WriteFailed {
                            app,
                            reason: error.to_string(),
                            restored,
                            changes,
                        });
                    }
                }
            }
        }
        finished(pending);
    }
}

/// Put the setting `watched` back to what the disk holds (`restored`),
/// when the failed write (`tried`) held an unsaved change to it and it has
/// had no change since (`changes`). True when it was put back.
fn put_back(
    kept: &Mutex<Kept>,
    watched: &(String, String),
    changes: u64,
    tried: &Map<String, Value>,
    restored: &Map<String, Value>,
) -> bool {
    let (app, key) = watched;
    let mut kept = kept.lock().unwrap();
    let newer = kept.changes.get(watched).copied().unwrap_or(0) != changes;
    if newer || tried.get(key) == restored.get(key) {
        return false;
    }
    let values = kept.values.entry(app.clone()).or_default();
    match restored.get(key) {
        Some(value) => values.insert(key.clone(), value.clone()),
        None => values.remove(key),
    };
    true
}

/// One change sent to the writer has been tried.
fn finished(pending: &Pending) {
    let mut count = pending.count.lock().unwrap();
    *count = count.saturating_sub(1);
    pending.done.notify_all();
}

impl FileSettings {
    /// Read every app's settings from the Capsule at `root`, and start the
    /// writer. Blocks on the disk: call it before the event loop.
    pub fn open(root: &Path) -> io::Result<Self> {
        let dir: PathBuf = root.join(APPS_DIR);
        let on_disk = load(&dir)?;
        let kept = Arc::new(Mutex::new(Kept {
            values: on_disk.clone(),
            changes: HashMap::new(),
            watched: None,
        }));
        let (writes, asked) = mpsc::channel();
        let (failed, failures) = unbounded();
        let pending = Arc::new(Pending::default());
        let (shared, counted) = (Arc::clone(&kept), Arc::clone(&pending));
        std::thread::Builder::new()
            .name("app-settings".into())
            .spawn(move || writer(&dir, on_disk, &shared, &asked, &counted, &failed))?;
        Ok(Self {
            kept,
            writes: Mutex::new(writes),
            pending,
            failures: Mutex::new(Some(failures)),
        })
    }

    /// The failed writes of an unsaved change to `app`'s setting `key`,
    /// from now on, each once that setting is put back to what the disk
    /// holds. Given once: later calls get `None`. Other failed writes are
    /// logged and their settings left as they are, to be tried again with
    /// their app's next change.
    pub fn failures(&self, app: &str, key: &str) -> Option<UnboundedReceiver<WriteFailed>> {
        let failures = self.failures.lock().unwrap().take()?;
        self.kept.lock().unwrap().watched = Some((app.to_string(), key.to_string()));
        Some(failures)
    }

    /// Wait until every change so far has been tried, for at most
    /// `within`. True when none is left. Blocks: call it off the
    /// foreground thread.
    pub fn wait_written(&self, within: Duration) -> bool {
        let until = Instant::now() + within;
        let mut count = self.pending.count.lock().unwrap();
        while *count > 0 {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            count = self.pending.done.wait_timeout(count, left).unwrap().0;
        }
        true
    }

    pub fn get(&self, app: &str, key: &str) -> Option<Value> {
        self.kept.lock().unwrap().values.get(app)?.get(key).cloned()
    }

    /// How many changes `app`'s setting `key` has had since launch.
    pub fn changes(&self, app: &str, key: &str) -> u64 {
        let watched = (app.to_string(), key.to_string());
        self.kept
            .lock()
            .unwrap()
            .changes
            .get(&watched)
            .copied()
            .unwrap_or(0)
    }

    /// Keep `value` as `app`'s setting `key`, or remove it (`None`), and
    /// answer once that is on the disk. When it cannot be, the setting is
    /// put back to what the disk holds, unless it changed again meanwhile,
    /// and the answer is why, in the system's words.
    pub fn keep(
        &self,
        app: &str,
        key: &str,
        value: Option<Value>,
    ) -> oneshot::Receiver<Result<(), String>> {
        let (answer, answered) = oneshot::channel();
        let mut kept = self.kept.lock().unwrap();
        let values = kept.values.entry(app.to_string()).or_default();
        match value {
            Some(value) => values.insert(key.to_string(), value),
            None => values.remove(key),
        };
        let changes = kept
            .changes
            .entry((app.to_string(), key.to_string()))
            .or_default();
        *changes += 1;
        let asked = Asked {
            key: key.to_string(),
            changes: *changes,
            answer,
        };
        drop(kept);
        self.ask(app, Some(asked));
        answered
    }

    pub fn set(&self, app: &str, key: &str, value: Value) {
        let mut kept = self.kept.lock().unwrap();
        kept.values
            .entry(app.to_string())
            .or_default()
            .insert(key.to_string(), value);
        *kept
            .changes
            .entry((app.to_string(), key.to_string()))
            .or_default() += 1;
        drop(kept);
        self.save(app);
    }

    pub fn remove(&self, app: &str, key: &str) {
        let mut kept = self.kept.lock().unwrap();
        let removed = match kept.values.get_mut(app) {
            Some(map) => map.remove(key).is_some(),
            None => false,
        };
        if removed {
            *kept
                .changes
                .entry((app.to_string(), key.to_string()))
                .or_default() += 1;
        }
        drop(kept);
        if removed {
            self.save(app);
        }
    }

    fn save(&self, app: &str) {
        self.ask(app, None);
    }

    fn ask(&self, app: &str, waiting: Option<Asked>) {
        let writes = self.writes.lock().unwrap();
        *self.pending.count.lock().unwrap() += 1;
        if writes.send((app.to_string(), waiting)).is_err() {
            // The writer is gone: nothing will be tried.
            *self.pending.count.lock().unwrap() -= 1;
        }
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
