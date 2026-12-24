// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Devices & sync, version 1: this computer, and the computers in the
//! account. The account's list of computers is not in the engine yet
//! (`account.devices`), so until this computer is signed in through the
//! account port the list is one row, this computer, built from its
//! identity and hardware. Its key's fingerprint and where the key is kept
//! are "Not available yet". Pairing, sync, the network and the history
//! come later and are drawn as such.

use ui::base::{h_flex, v_flex};
use ui::component::setting::{SettingField, SettingItem};
use ui::extra::common::Tone;
use ui::extra::status_badge::StatusBadge;
use ui::{ParentElement as _, SharedString, Styled as _};

use super::super::account_port::AccountComputer;
use super::super::data::Loaded;
use super::super::dialogs::account::Which;
use super::super::{ids, states};
use super::account::{day, opens_id};
use super::PageInputs;

pub const PAGE: &str = "devices";

/// The control first on the page, for tests.
pub const FIRST: &str = "name";

/// Said under the list's one row while the account's list is not there.
pub const ONE_ROW: &str = "Other computers show here once you sign in on them.";

/// Said there when the engine can't list a signed-in account's computers.
pub const NOT_LISTED: &str = "Other computers in this account can\u{2019}t be shown yet.";

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let later = |name: &str, title: &'static str| {
        states::later(
            ids::control(PAGE, name),
            title,
            "Comes with device pairing.",
        )
        .keywords([title, "Devices & sync"])
    };
    Some(match title {
        "This computer" => this_computer(inputs),
        "Computers in this account" => computers(inputs),
        "Other devices" => vec![
            SettingItem::render(|_, _, _| {
                states::empty(
                    ids::control(PAGE, "other-devices"),
                    "No other devices yet",
                    "Phones and other devices join once pairing comes.",
                    None,
                )
            })
            .keywords(["Other devices", "Devices & sync"]),
            later(
                "allow-connections",
                "Allow connections from my other devices",
            ),
            later("add-device", "Add a device"),
            later("join-another-computer", "Join another computer"),
            later("device-page", "A device\u{2019}s own page"),
        ],
        "Sync" => vec![later("sync", "Sync")],
        "Network" => vec![later("network", "Network")],
        "History" => vec![later("history", "History")],
        _ => return None,
    })
}

/// This computer's name as the system gives it, without a local suffix.
/// Read from the system once: pages are drawn often.
pub fn computer_name() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let name = gethostname::gethostname().to_string_lossy().into_owned();
        name.strip_suffix(".local").unwrap_or(&name).to_string()
    })
    .clone()
}

/// What this computer is, from the engine's hardware profile.
pub fn kind(inputs: &PageInputs) -> Option<String> {
    let profile = inputs.account.profile.ready()?;
    let gb = profile.total_memory_bytes as f64 / (1u64 << 30) as f64;
    Some(format!(
        "A {} computer, {gb:.0} GB of memory",
        profile.profile
    ))
}

fn value(name: &str, title: &'static str, text: String) -> SettingItem {
    let id = ids::control(PAGE, name);
    SettingItem::new(
        title,
        SettingField::render(move |_, _, _| {
            states::findable(id.clone(), ui::div().child(text.clone()))
        }),
    )
    .keywords([title, "This computer", "Devices & sync"])
}

fn this_computer(inputs: &PageInputs) -> Vec<SettingItem> {
    let kind = match &inputs.account.profile {
        Loaded::Ready(_) => kind(inputs).unwrap_or_default(),
        Loaded::Waiting if inputs.engine.is_some() => "Checking with the engine".into(),
        Loaded::Waiting => "Unknown: this needs the engine".into(),
        Loaded::Failed(why) => format!("Could not check: {why}"),
    };
    vec![
        // A name kept in the account's own records is not in the engine
        // yet; until then, the system's name for this computer.
        value(FIRST, "Name", computer_name()),
        value("kind", "Kind", kind),
        // `account.devices` gives the key's fingerprint and its store.
        states::not_available(
            ids::control(PAGE, "fingerprint"),
            "Key fingerprint",
            "This needs an engine update.",
        )
        .keywords(["Key fingerprint", "Devices & sync"]),
        states::not_available(
            ids::control(PAGE, "key-store"),
            "Where the key is kept",
            "This needs an engine update.",
        )
        .keywords(["Where the key is kept", "Devices & sync"]),
    ]
}

/// The account's computers, or this computer alone until there is one.
fn listed(inputs: &PageInputs) -> Vec<AccountComputer> {
    if inputs.account.signed_in().is_some() {
        if let Some(computers) = inputs.account.computers.ready() {
            return computers.clone();
        }
    }
    vec![AccountComputer {
        id: "this".into(),
        name: computer_name(),
        kind: kind(inputs).unwrap_or_default(),
        added_at: None,
        fingerprint: None,
        this: true,
        waiting: false,
    }]
}

fn computers(inputs: &PageInputs) -> Vec<SettingItem> {
    let list = listed(inputs);
    let only = list.len() <= 1;
    let mut rows: Vec<SettingItem> = list
        .into_iter()
        .map(|computer| computer_row(computer, only, inputs))
        .collect();
    let note = match (inputs.account.signed_in(), &inputs.account.computers) {
        (None, _) => Some(ONE_ROW.to_owned()),
        (Some(account), Loaded::Failed(_)) if account.computers.is_none() => {
            Some(NOT_LISTED.to_owned())
        }
        (Some(_), Loaded::Failed(why)) => Some(format!(
            "Other computers in this account could not be shown: {why}"
        )),
        _ => None,
    };
    if let Some(note) = note {
        rows.push(
            SettingItem::render(move |_, _, _| {
                states::findable(
                    ids::control(PAGE, "computers"),
                    ui::div().child(note.clone()),
                )
            })
            .keywords(["Computers in this account", "Devices & sync"]),
        );
    }
    rows
}

fn computer_row(computer: AccountComputer, only: bool, inputs: &PageInputs) -> SettingItem {
    let id = ids::control(PAGE, &format!("computers.{}", super::slug(&computer.id)));
    let mut about = vec![computer.kind.clone()];
    if let Some(at) = computer.added_at {
        about.push(format!("added {}", day(at)));
    }
    about.push(match &computer.fingerprint {
        Some(print) => format!("key {print}"),
        None => "key fingerprint: Not available yet".into(),
    });
    // Removing needs `account.remove_device`; never the only computer
    // unless its kit is saved.
    let usable = inputs.account.sign_in && inputs.account.signed_in().is_some();
    let guard = only && inputs.kit_guard;
    let remove = opens_id(
        inputs,
        ids::part(&id, "remove"),
        "Remove\u{2026}",
        usable && !guard && !computer.this,
        Which::Remove(computer.id.clone()),
    );
    let (this, waiting) = (computer.this, computer.waiting);
    let why: Option<&'static str> = if !usable {
        Some("Not available yet")
    } else if computer.this {
        Some("Sign out on Account to remove this computer")
    } else {
        None
    };
    let left_out = inputs.left_out;
    let field = SettingField::render(move |_, _, _| {
        let mut row = h_flex().gap_2();
        if this {
            row = row.child(StatusBadge::new("this", "This computer").tone(Tone::Info));
        }
        if waiting {
            row = row.child(
                StatusBadge::new("waiting", "A change is waiting to reach the chain")
                    .tone(Tone::Warning),
            );
        }
        if !left_out {
            return states::findable(id.clone(), row);
        }
        let mut column = v_flex().gap_1().child(remove());
        if let Some(why) = why {
            column = column.child(ui::div().child(why));
        }
        states::findable(id.clone(), row.child(column))
    });
    SettingItem::new(SharedString::from(computer.name), field)
        .description(SharedString::from(about.join(", ")))
        .keywords(["Computers in this account", "Devices & sync"])
}
