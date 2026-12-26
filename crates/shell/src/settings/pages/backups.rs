// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Backups: snapshots of the Capsule to a folder, on a schedule, and
//! restoring them. With an engine that has the backup calls, every row
//! works through them (`backup_ops`); with one that hasn't, the page is
//! drawn whole with every control waiting. How many are kept is fixed in
//! this version, and said.

use std::rc::Rc;

use ui::base::{h_flex, v_flex};
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::setting::{SettingField, SettingItem};
use ui::component::{Disableable as _, Sizable as _};
use ui::{IntoElement as _, ParentElement as _, SharedString, Styled as _};

use super::super::backup_ops::{every_from, every_key, BackupData, Doing, Restoring};
use super::super::backup_port::{Backup, Destination, Snapshot, Work};
use super::super::data::Loaded;
use super::super::{engine::NEEDS_UPDATE, ids, states, Settings};
use super::account::day;
use super::models::size_words;
use super::PageInputs;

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

/// Makes a button each time a row is drawn.
type Make = Rc<dyn Fn() -> Button>;

/// A button that asks `act` of Settings.
fn button(
    inputs: &PageInputs,
    id: SharedString,
    label: impl Into<SharedString>,
    disabled: bool,
    act: impl Fn(&mut Settings, &mut ui::Context<Settings>) + Clone + 'static,
) -> Make {
    let (view, label) = (inputs.view.clone(), label.into());
    Rc::new(move || {
        let (view, act) = (view.clone(), act.clone());
        Button::new(id.clone())
            .label(label.clone())
            .small()
            .outline()
            .disabled(disabled)
            .on_click(move |_, _, cx| {
                let _ = view.update(cx, |view, cx| act(view, cx));
            })
    })
}

/// A row whose control is `part`, saying `line` under its title.
fn row(title: &'static str, line: String, part: Make) -> SettingItem {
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

/// "Saved Dec 26, 2026 on Studio Mac, 1.2 GB".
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
        let what = match running.what {
            Work::Fetching => "Fetching a backup",
            _ => "Backing up",
        };
        return match running.total {
            Some(total) if total > 0 => format!("{what}: {}%", running.done * 100 / total),
            _ => format!("{what}\u{2026}"),
        };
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

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let data = &inputs.backups;
    let backup = match &data.backup {
        Loaded::Ready(backup) => backup,
        Loaded::Failed(why) => return waiting(title, why),
        Loaded::Waiting => return waiting(title, NEEDS_UPDATE),
    };
    let busy = data.busy();
    let has_folder = folder(backup).is_some();
    let items = match title {
        "Automatic backups" => {
            let mut items = Vec::new();
            if backup.last.is_none() {
                items.push(tag(
                    SettingItem::render(|_, _, _| {
                        states::empty(ids::control(PAGE, NONE), "No backups", CHOOSE_FIRST, None)
                    }),
                    "Automatic backups",
                ));
            }
            let (view, every) = (inputs.view.clone(), backup.every);
            let on = backup.automatic;
            let automatic = SettingField::switch(
                move |_| on,
                move |on, cx| {
                    let _ = view.update(cx, |v, cx| v.set_backup_automatic(on, every, cx));
                },
            );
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
                .map(|key| (SharedString::from(key), SharedString::from(capital(key))))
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
            items.push(row("Destination folder", line, change));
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
                row("Back up now", String::new(), now),
            ];
            if let Some(theirs) = &data.conflict {
                let line = format!("Another computer backed up here since. {}.", about(theirs));
                let number = theirs.number;
                let on_top = button(
                    inputs,
                    ids::control(PAGE, "conflict"),
                    "Back up on top of it",
                    busy,
                    move |v, cx| v.back_up_now(Some(number), cx),
                );
                items.push(row("Someone else\u{2019}s backup", line, on_top));
            }
            items
        }
        "Snapshots" => vec![snapshots(&data.snapshots)],
        "Restore" => restore(inputs, data.restoring.as_ref(), busy, data.doing),
        "Cloud copy" => vec![later("vault", "Isonomic Vault")],
        _ => return None,
    };
    Some(items)
}

fn capital(key: &str) -> String {
    let mut chars = key.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// This Capsule's snapshots at its destination, newest first.
fn snapshots(listed: &Loaded<super::super::backup_port::Snapshots>) -> SettingItem {
    let lines: Vec<String> = match listed {
        Loaded::Ready(listed) if listed.items.is_empty() => vec!["None yet.".to_owned()],
        Loaded::Ready(listed) => listed.items.iter().take(10).map(about).collect(),
        Loaded::Failed(why) => vec![why.clone()],
        Loaded::Waiting => vec!["Reading\u{2026}".to_owned()],
    };
    let id = ids::control(PAGE, "snapshots");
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

/// Restore from a folder: pick it, pick a snapshot, then restart.
fn restore(
    inputs: &PageInputs,
    restoring: Option<&Restoring>,
    busy: bool,
    doing: Option<Doing>,
) -> Vec<SettingItem> {
    let pick = button(
        inputs,
        ids::control(PAGE, "restore"),
        "Restore from a backup\u{2026}",
        busy,
        |v, cx| v.choose_restore_folder(cx),
    );
    let line =
        "Brings back chats, memory, settings and files on a computer that has none yet.".to_owned();
    let mut items = vec![row("Restore from a backup", line, pick)];
    if let Some(restoring) = restoring {
        items.push(restore_step(inputs, restoring, busy, doing));
    }
    items.push(later(
        "move-to-another-computer",
        "Move to another computer",
    ));
    items
}

fn restore_step(
    inputs: &PageInputs,
    restoring: &Restoring,
    busy: bool,
    doing: Option<Doing>,
) -> SettingItem {
    let id = ids::control(PAGE, "restore-from");
    let cancel = button(
        inputs,
        ids::part(&id, "cancel"),
        "Cancel",
        false,
        |v, cx| v.cancel_restore(cx),
    );
    if restoring.ready.is_some() {
        let finish = button(
            inputs,
            ids::part(&id, "restart"),
            "Restart to finish",
            busy,
            |v, cx| v.finish_restore(cx),
        );
        let field = SettingField::render(move |_, _, _| {
            h_flex().gap_2().child(cancel()).child(finish().primary())
        });
        let line = "Fetched. Isonomic restarts its engine to put it in place.";
        return tag(
            SettingItem::new("Restore", field).description(line),
            "Restore",
        );
    }
    let choices: Vec<Make> = match &restoring.snapshots {
        Loaded::Ready(listed) => listed
            .items
            .iter()
            .take(10)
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
    let line = match (&restoring.snapshots, doing) {
        (_, Some(Doing::Fetching)) => "Fetching\u{2026}".to_owned(),
        (Loaded::Waiting, _) => "Reading the folder\u{2026}".to_owned(),
        (Loaded::Failed(why), _) => why.clone(),
        (Loaded::Ready(listed), _) if listed.items.is_empty() => {
            format!("No backups in {}.", restoring.folder)
        }
        (Loaded::Ready(_), _) => format!("Pick a backup from {}.", restoring.folder),
    };
    let field = SettingField::render(move |_, _, _| {
        v_flex()
            .gap_1()
            .children(choices.iter().map(|make| make()))
            .child(cancel())
            .into_any_element()
    });
    tag(
        SettingItem::new("Restore", field).description(SharedString::from(line)),
        "Restore",
    )
}

/// Every row waiting, with `why`: an engine without the backup calls.
fn waiting(title: &str, why: &str) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Automatic backups" => vec![
            tag(
                SettingItem::render(|_, _, _| {
                    states::empty(ids::control(PAGE, NONE), "No backups", NONE_YET, None)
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
