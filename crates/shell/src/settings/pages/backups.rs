// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Backups: snapshots of the Capsule to a folder, on a schedule, and
//! restoring them. With an engine that has the backup calls, every row
//! works through them (`backup_ops`); with one that hasn't, the page is
//! drawn whole with every control waiting. How many are kept is fixed in
//! this version, and said.

use std::rc::Rc;
use ui::assets::IconName;

use ui::base::{h_flex, v_flex};
use ui::component::button::ButtonVariants as _;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::switch::Switch;
use ui::component::Disableable as _;
use ui::{App, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window};

use super::super::backup_ops::{every_from, every_key, BackupData};
use super::super::backup_port::{Backup, Destination, Running, Snapshot, Snapshots, Work};
use super::super::data::Loaded;
use super::super::engine::NEEDS_UPDATE;
use super::super::{ids, states, Settings};
use super::account::{self, day, Make};
use super::models::{capitalised, size_words};
use super::PageInputs;
use crate::workspace::engine::OLDER_ENGINE;

pub const PAGE: &str = "backups";

/// Said before anything is set up. Nothing below can be set yet, so it
/// does not ask for a folder.
pub const NONE_YET: &str =
    "No backups yet. Backing up needs an engine update; nothing below can be set until then.";

/// Said once the engine backs up, before the first snapshot.
pub const CHOOSE_FIRST: &str = "No backups yet. Choose a folder or a disk to back up to.";

/// How many are kept, fixed in this version.
pub const KEEP: &str = "7 daily, 4 weekly, 12 monthly";

/// Said under Keep, since nothing is backed up yet.
pub const KEEP_WHEN: &str = "How many will be kept once backups start.";

/// The control first on the page, for tests.
pub const FIRST: &str = "destination";

/// Said on an empty page.
pub const NONE: &str = "none-yet";

const MODELS: &str = "Models are not backed up. They can be downloaded again.";

fn tag(item: SettingItem, title: &str) -> SettingItem {
    item.keywords([title, "Backups"])
}

fn waits(name: &str, title: &'static str, why: &str) -> SettingItem {
    let why = SharedString::from(why.to_owned());
    tag(
        states::not_available(ids::control(PAGE, name), title, why),
        title,
    )
}

fn later(name: &str, title: &'static str) -> SettingItem {
    tag(
        states::later(ids::control(PAGE, name), title, "Comes in a later version."),
        title,
    )
}

fn keep() -> SettingItem {
    let field = SettingField::render(|_, _, _| states::findable(ids::control(PAGE, "keep"), KEEP));
    tag(
        SettingItem::new("Keep", field).description(KEEP_WHEN),
        "Keep",
    )
}

/// A button that asks `act` of Settings, drawn with Account's.
fn button(
    inputs: &PageInputs,
    id: SharedString,
    label: impl Into<SharedString>,
    disabled: bool,
    act: impl Fn(&mut Settings, &mut ui::Context<Settings>) + 'static,
) -> Make {
    account::button(id, label, !disabled, asks(inputs, act))
}

/// `act`, run on Settings from a press.
fn asks(
    inputs: &PageInputs,
    act: impl Fn(&mut Settings, &mut ui::Context<Settings>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let view = inputs.view.clone();
    move |_, cx| {
        let _ = view.update(cx, |view, cx| act(view, cx));
    }
}

/// A row whose control is `part`, saying `line` under its title.
fn row<E: ui::IntoElement + 'static>(
    title: &'static str,
    line: String,
    part: impl Fn() -> E + 'static,
) -> SettingItem {
    let field = SettingField::render(move |_, _, _| part());
    tag(
        SettingItem::new(title, field).description(SharedString::from(line)),
        title,
    )
}

/// A row that says `line`, findable as `name`.
fn says(name: &str, title: &'static str, line: String) -> SettingItem {
    let id = ids::control(PAGE, name);
    let field = SettingField::render(move |_, _, _| states::findable(id.clone(), line.clone()));
    tag(SettingItem::new(title, field), title)
}

/// "Saved Dec 26, 2026 on the office computer, 1.2 GB".
fn about(snapshot: &Snapshot) -> String {
    let made = day(snapshot.made_at);
    let size = size_words(snapshot.bytes);
    match &snapshot.computer {
        Some(computer) => format!("Saved {made} on {computer}, {size}"),
        None => format!("Saved {made}, {size}"),
    }
}

fn folder(backup: &Backup) -> Option<&str> {
    match &backup.destination {
        Some(Destination::Folder { path }) => Some(path),
        _ => None,
    }
}

/// What Last good backup says.
pub fn status_line(backup: &Backup, data: &BackupData) -> String {
    if let Some(running) = &backup.running {
        return status_line_of(running);
    }
    if let Some(why) = &data.failed {
        return why.clone();
    }
    if let Some(problem) = &backup.problem {
        return format!("The last backup failed: {}", problem.message);
    }
    match &backup.last {
        Some(last) => about(last),
        None => "Nothing backed up yet.".to_owned(),
    }
}

/// "Backing up: 40%", or what else runs.
fn status_line_of(running: &Running) -> String {
    let what = match running.what {
        Work::Fetching => "Fetching a backup",
        _ => "Backing up",
    };
    match running.total {
        Some(total) if total > 0 => format!("{what}: {}%", running.done * 100 / total),
        _ => format!("{what}\u{2026}"),
    }
}

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let data = &inputs.backups;
    let backup = match &data.backup {
        Loaded::Ready(backup) => backup,
        Loaded::Failed(why) if why == NEEDS_UPDATE || why == OLDER_ENGINE => {
            return waiting(title, why)
        }
        Loaded::Failed(why) => return not_read(title, inputs, Some(why.clone())),
        // Not asked: no engine to ask. The page is drawn whole, waiting.
        Loaded::Waiting if !data.asked => return waiting(title, states::OFFLINE),
        Loaded::Waiting => return not_read(title, inputs, None),
    };
    let busy = data.busy();
    let has_folder = folder(backup).is_some();
    let items = match title {
        "Automatic backups" => {
            let mut items = Vec::new();
            if backup.last.is_none() && !has_folder {
                items.push(tag(
                    SettingItem::render(|_, _, _| {
                        states::empty(
                            ids::control(PAGE, NONE),
                            IconName::Archive,
                            "No backups",
                            CHOOSE_FIRST,
                            None,
                        )
                    }),
                    "Automatic backups",
                ));
            }
            let (view, every) = (inputs.view.clone(), backup.every);
            let (on, off) = (backup.automatic, busy || !has_folder);
            let automatic = SettingField::render(move |_, _, _| {
                let view = view.clone();
                Switch::new(ids::control(PAGE, "automatic"))
                    .checked(on)
                    .disabled(off)
                    .on_click(move |on, _, cx| {
                        let _ = view.update(cx, |v, cx| v.set_backup_automatic(*on, every, cx));
                    })
            });
            items.push(tag(
                SettingItem::new("Back up automatically", automatic)
                    .description(match has_folder {
                        true => "Saves what changed since the last backup.",
                        false => "Choose a folder first.",
                    })
                    .disabled(busy || !has_folder),
                "Back up automatically",
            ));
            let options = ["hourly", "daily", "weekly"]
                .map(|key| {
                    (
                        SharedString::from(key),
                        SharedString::from(capitalised(key)),
                    )
                })
                .to_vec();
            let (view, on) = (inputs.view.clone(), backup.automatic);
            let chosen = SharedString::from(every_key(backup.every));
            let often = SettingField::dropdown(
                options,
                move |_| chosen.clone(),
                move |key, cx| {
                    let every = every_from(&key);
                    let _ = view.update(cx, |v, cx| v.set_backup_automatic(on, every, cx));
                },
            );
            items.push(tag(
                SettingItem::new("How often", often).disabled(busy || !has_folder),
                "How often",
            ));
            let line = match folder(backup) {
                Some(path) => format!("{path}. {MODELS}"),
                None => MODELS.to_owned(),
            };
            let change = button(
                inputs,
                ids::control(PAGE, "destination"),
                if has_folder {
                    "Change\u{2026}"
                } else {
                    "Choose\u{2026}"
                },
                busy,
                |v, cx| v.choose_backup_folder(cx),
            );
            items.push(row("Destination folder", line, move || change()));
            items.push(keep());
            items
        }
        "Status" => {
            let line = status_line(backup, data);
            let now = button(
                inputs,
                ids::control(PAGE, "now"),
                "Back up now",
                busy || !has_folder || backup.running.is_some(),
                |v, cx| v.back_up_now(None, cx),
            );
            let mut items = vec![
                says("status", "Last good backup", line),
                row("Back up now", String::new(), move || now()),
            ];
            if let Some(theirs) = &data.conflict {
                // It may be this computer's own, from a save whose answer was lost:
                // `about` names the computer either way.
                let line = format!("A newer backup is in this folder. {}.", about(theirs));
                let number = theirs.number;
                let id = ids::control(PAGE, "conflict");
                let on_top = button(
                    inputs,
                    id.clone(),
                    "Back up on top of it",
                    busy,
                    move |v, cx| v.back_up_now(Some(number), cx),
                );
                let keep = button(inputs, ids::part(&id, "keep"), "Keep it", busy, |v, cx| {
                    v.keep_their_backup(cx)
                });
                let both = move || h_flex().gap_2().child(keep()).child(on_top());
                items.push(row("Newer backup", line, both));
            }
            items
        }
        "Snapshots" => vec![snapshots(inputs, &data.snapshots)],
        "Restore" => restore(inputs, data),
        "Cloud copy" => vec![later("vault", "Isonomic Vault")],
        _ => return None,
    };
    Some(items)
}

/// This Capsule's snapshots at its destination, newest first.
fn snapshots(inputs: &PageInputs, listed: &Loaded<Snapshots>) -> SettingItem {
    let id = ids::control(PAGE, "snapshots");
    let lines: Vec<String> = match listed {
        Loaded::Ready(listed) if listed.items.is_empty() => vec!["None yet.".to_owned()],
        Loaded::Ready(listed) => listed.items.iter().map(about).collect(),
        Loaded::Failed(why) => {
            let (why, retry) = (why.clone(), retry(inputs));
            return tag(
                SettingItem::render(move |_, _, _| {
                    states::failed(id.clone(), why.clone(), retry.clone())
                }),
                "Recent snapshots",
            );
        }
        Loaded::Waiting => {
            return tag(
                SettingItem::render(move |_, _, _| states::loading(id.clone(), "Snapshots")),
                "Recent snapshots",
            )
        }
    };
    tag(
        SettingItem::render(move |_, _, _| {
            states::findable(
                id.clone(),
                v_flex()
                    .gap_1()
                    .children(lines.clone().into_iter().map(|line| ui::div().child(line))),
            )
        }),
        "Recent snapshots",
    )
}

/// Read the backup again.
fn retry(inputs: &PageInputs) -> states::Action {
    Rc::new(asks(inputs, |v, cx| v.read_backup(cx)))
}

/// Restore from a folder: pick it, pick a snapshot, then restart. A fetch
/// the engine holds is shown whoever started it.
fn restore(inputs: &PageInputs, data: &BackupData) -> Vec<SettingItem> {
    let under_way = data.restoring.is_some() || data.fetched() || data.fetching();
    let pick = button(
        inputs,
        ids::control(PAGE, "restore"),
        "Restore from a backup\u{2026}",
        data.busy() || under_way,
        |v, cx| v.choose_restore_folder(cx),
    );
    let mut line =
        "Brings back chats, memory, settings and files on a computer that has none yet.".to_owned();
    if let (false, Some(why)) = (under_way, &data.restore_failed) {
        line = format!("{line} {why}");
    }
    let mut items = vec![row("Restore from a backup", line, move || pick())];
    if under_way {
        items.push(restore_step(inputs, data));
    }
    items.push(later(
        "move-to-another-computer",
        "Move to another computer",
    ));
    items
}

/// The restore under way: its snapshots to pick from, its fetch, or the
/// restart that finishes it; each can be cancelled.
fn restore_step(inputs: &PageInputs, data: &BackupData) -> SettingItem {
    let (id, busy) = (ids::control(PAGE, "restore-from"), data.busy());
    let cancel = button(
        inputs,
        ids::part(&id, "cancel"),
        "Cancel",
        false,
        |v, cx| v.cancel_restore(cx),
    );
    let failed = data
        .restore_failed
        .as_deref()
        .or(inputs.ops.restart_failed.as_deref());
    let said = |line: String| match failed {
        Some(why) => SharedString::from(format!("{line} {why}")),
        None => SharedString::from(line),
    };
    if data.fetched() {
        let finish = button(
            inputs,
            ids::part(&id, "restart"),
            "Restart to finish",
            busy || inputs.ops.restarting,
            |v, cx| v.finish_restore(cx),
        );
        let field = SettingField::render(move |_, _, _| {
            h_flex().gap_2().child(cancel()).child(finish().primary())
        });
        let line = "Fetched. Isonomic restarts its engine to put it in place.".to_owned();
        return tag(
            SettingItem::new("Restore", field).description(said(line)),
            "Restore",
        );
    }
    if data.fetching() {
        let field = SettingField::render(move |_, _, _| cancel());
        let line = match data.backup.ready().and_then(|b| b.running.as_ref()) {
            Some(running) => status_line_of(running),
            None => "Fetching\u{2026}".to_owned(),
        };
        return tag(
            SettingItem::new("Restore", field).description(said(line)),
            "Restore",
        );
    }
    let Some(restoring) = &data.restoring else {
        return tag(
            SettingItem::new("Restore", SettingField::render(move |_, _, _| cancel())),
            "Restore",
        );
    };
    let choices: Vec<Make> = match &restoring.snapshots {
        Loaded::Ready(listed) => listed
            .items
            .iter()
            .enumerate()
            .map(|(ix, snapshot)| {
                let snapshot = snapshot.clone();
                let label = about(&snapshot);
                button(
                    inputs,
                    ids::part(&id, &ix.to_string()),
                    label,
                    busy,
                    move |v, cx| v.restore_snapshot(snapshot.clone(), cx),
                )
            })
            .collect(),
        _ => Vec::new(),
    };
    let line = match &restoring.snapshots {
        Loaded::Waiting => "Reading the folder\u{2026}".to_owned(),
        Loaded::Failed(why) => why.clone(),
        Loaded::Ready(listed) if listed.items.is_empty() => {
            format!("No backups in {}.", restoring.folder)
        }
        Loaded::Ready(_) => format!("Pick a backup from {}.", restoring.folder),
    };
    let field = SettingField::render(move |_, _, _| {
        v_flex()
            .gap_1()
            .children(choices.iter().map(|make| make()))
            .child(cancel())
            .into_any_element()
    });
    tag(
        SettingItem::new("Restore", field).description(said(line)),
        "Restore",
    )
}

/// Every row in its place while the backup is read, or with the engine's
/// words and Retry when reading it failed.
fn not_read(title: &str, inputs: &PageInputs, why: Option<String>) -> Option<Vec<SettingItem>> {
    let first = match title {
        "Automatic backups" => "Back up automatically",
        "Status" => "Last good backup",
        "Snapshots" => "Recent snapshots",
        "Restore" => "Restore from a backup",
        "Cloud copy" => return Some(vec![later("vault", "Isonomic Vault")]),
        _ => return None,
    };
    let id = ids::control(PAGE, "reading");
    let retry = retry(inputs);
    let field = SettingField::render(move |_, _, _| match &why {
        Some(why) => states::failed(id.clone(), why.clone(), retry.clone()).into_any_element(),
        None => states::loading(id.clone(), "Backups").into_any_element(),
    });
    Some(vec![tag(SettingItem::new(first, field), first)])
}

/// Every row waiting, with `why`: an engine without the backup calls.
fn waiting(title: &str, why: &str) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Automatic backups" => vec![
            tag(
                SettingItem::render(|_, _, _| {
                    states::empty(
                        ids::control(PAGE, NONE),
                        IconName::Archive,
                        "No backups",
                        NONE_YET,
                        None,
                    )
                }),
                "Automatic backups",
            ),
            waits("automatic", "Back up automatically", why),
            waits("how-often", "How often", why),
            waits("destination", "Destination folder", why).description(MODELS),
            keep(),
        ],
        "Status" => vec![
            waits("status", "Last good backup", why),
            waits("now", "Back up now", why),
        ],
        "Snapshots" => vec![waits("snapshots", "Recent snapshots", why)],
        "Restore" => vec![
            waits("restore", "Restore from a backup", why),
            later("move-to-another-computer", "Move to another computer"),
        ],
        "Cloud copy" => vec![later("vault", "Isonomic Vault")],
        _ => return None,
    };
    Some(items)
}
