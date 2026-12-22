// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compute: what this computer has to run models on and what runs on it,
//! in three views (Hardware, Flow, List) with an inspector for whatever is
//! picked. Version 1 is this device only, on the calls the engine has:
//! memory from its hardware profile (`system.profile`), the installed
//! models from the catalogue (`models.catalogue`), and the disk from the
//! system. Live figures, the chip and GPU, other devices, links, moving a
//! model and the sharing settings wait on the engine's `compute` interface
//! (G10): those rows say "Not available yet" or "Later", and no figure on
//! the page is made up. Flow is empty until there is something to show.

use isonomic_proto::models::CatalogueEntry;
use ui::component::button::Button;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::Sizable as _;
use ui::extra::common::Tone;
use ui::extra::status_badge::StatusBadge;
use ui::{ParentElement as _, SharedString, Styled as _};

use super::super::data::Loaded;
use super::super::{engine::NEEDS_UPDATE, ids, states};
use super::models::{size_words, state_word, LOAD};
use super::{devices, slug, storage, PageInputs};

pub const PAGE: &str = "compute";

/// The control first on the page's own rows, for tests.
pub const FIRST: &str = "this-device";

/// The view the person last chose, kept in the window's settings.
pub const VIEW: &str = "compute.view";

/// The views, in the order of the page's tabs, as kept under `VIEW`.
pub const VIEWS: [&str; 3] = ["hardware", "flow", "list"];

/// The List view, chosen first when motion is reduced.
pub const LIST: usize = 2;

pub const ADD_ANOTHER: &str = "Add another of your devices to pool their compute.";
pub const PAIRING: &str = "Pairing devices is coming.";
pub const FLOW_EMPTY: &str = "Flow shows how requests travel once you have more than one \
                              device or the engine reports live figures.";

/// Why a row waits: the engine has no `compute` calls yet.
pub const NEEDS_COMPUTE: &str = "This needs an engine update that reports live compute.";

fn tag(item: SettingItem, title: &str) -> SettingItem {
    item.keywords([title, "Compute"])
}

fn waits(name: &str, title: &'static str, why: &'static str) -> SettingItem {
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

/// A value under the id `id`.
fn value(id: SharedString, title: impl Into<SharedString>, said: String) -> SettingItem {
    let title = title.into();
    tag(
        SettingItem::new(
            title.clone(),
            SettingField::render(move |_, _, _| {
                states::findable(
                    id.clone(),
                    ui::div().child(SharedString::from(said.clone())),
                )
            }),
        ),
        &title,
    )
}

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Devices" => vec![add_device(inputs)],
        "This device" => this_device(inputs),
        "Running here" => running_here(inputs),
        "Flow" => vec![flow(inputs)],
        "On this device" => super::compute_list::on_this_device(inputs),
        // G10: the sharing settings are written through `compute.settings`.
        "Sharing" => vec![
            later("keep-free", "Memory to keep free for other apps"),
            later(
                "share-models",
                "Let my other devices use this computer\u{2019}s models",
            ),
            later("battery", "Do not serve other devices on battery"),
            later(
                "host-sandboxes",
                "Host agent sandboxes for my other devices",
            ),
        ],
        "Inspector" => inspector(inputs),
        _ => return None,
    };
    Some(items)
}

fn add_device(inputs: &PageInputs) -> SettingItem {
    let selection = inputs.selection.clone();
    let id = ids::control(PAGE, "add-device");
    let field = SettingField::render(move |_, _, _| {
        let selection = selection.clone();
        Button::new(id.clone())
            .label("Add a device")
            .small()
            .outline()
            .on_click(move |_, _, cx| {
                // Pairing is later: Devices & sync is where it will be.
                selection.update(cx, |selection, cx| selection.select_page_key("devices", cx));
            })
    });
    tag(
        SettingItem::new("Add a device", field).description(format!("{ADD_ANOTHER} {PAIRING}")),
        "Add a device",
    )
}

/// This computer's memory, from the engine's hardware profile.
pub fn memory_words(inputs: &PageInputs) -> String {
    match (&inputs.engine, &inputs.models.profile) {
        (None, _) => "Unknown: this needs the engine".into(),
        (_, Loaded::Ready(profile)) => format!(
            "{} \u{b7} {} free",
            size_words(profile.total_memory_bytes),
            size_words(profile.available_memory_bytes)
        ),
        (_, Loaded::Failed(why)) => why.clone(),
        (_, Loaded::Waiting) if inputs.offline => {
            "Not known while the engine is not running.".into()
        }
        (_, Loaded::Waiting) => "Reading\u{2026}".into(),
    }
}

/// What the engine calls this computer's class of hardware.
pub fn profile_words(inputs: &PageInputs) -> Option<String> {
    let profile = inputs.models.profile.ready()?;
    Some(format!("{} profile", profile.profile))
}

/// The device card, as rows: the name with its badge, memory, disk, and
/// the figures that wait on the engine.
fn this_device(inputs: &PageInputs) -> Vec<SettingItem> {
    vec![
        device_row(inputs),
        value(ids::control(PAGE, "memory"), "Memory", memory_words(inputs)),
        value(
            ids::control(PAGE, "disk"),
            "Disk",
            storage::disk_words(inputs),
        ),
        // G10: the fuller capacity record (chip, GPU cores, power) is not on
        // the wire yet; the profile carries only memory.
        waits("gpu", "Chip and GPU", NEEDS_UPDATE),
        // G10: memory in use, GPU load and speed come from live samples.
        waits("meters", "Memory in use, GPU load and speed", NEEDS_COMPUTE),
    ]
}

/// This computer's row: picking it shows it in the inspector.
fn device_row(inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let picked = inputs.compute.selected.is_none();
    let id = ids::control(PAGE, FIRST);
    let name = devices::computer_name();
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        ui::base::h_flex()
            .gap_2()
            .items_center()
            .child(states::findable(
                ids::part(&id, "badge"),
                StatusBadge::new("badge", "This device").tone(Tone::Info),
            ))
            .child(
                Button::new(id.clone())
                    .label(if picked { "Selected" } else { "Select" })
                    .small()
                    .outline()
                    .toggled(picked)
                    .on_click(move |_, _, cx| {
                        let _ = view.update(cx, |view, cx| view.pick_on_compute(None, cx));
                    }),
            )
    });
    let item = SettingItem::new(SharedString::from(name.clone()), field);
    let item = match profile_words(inputs) {
        Some(words) => item.description(words),
        None => item,
    };
    item.keywords([name.as_str(), "This device", "Compute"])
}

/// One chip per installed model. The engine does not say yet which
/// models are loaded, how much memory each holds, or which are pinned.
fn running_here(inputs: &PageInputs) -> Vec<SettingItem> {
    let id = ids::control(PAGE, "running-here");
    if let Some(item) = super::models::not_listed(
        id.clone(),
        ("Compute", "Running here"),
        &inputs.models.catalogue,
        inputs,
        LOAD,
    ) {
        return vec![item];
    }
    let models = inputs.models.installed().unwrap_or_default();
    let mut rows: Vec<SettingItem> = if models.is_empty() {
        vec![tag(
            SettingItem::render(move |_, _, _| {
                states::empty(
                    ids::part(&id, "empty"),
                    "Nothing runs here yet",
                    "Install a model in Models to run it on this computer.",
                    None,
                )
            }),
            "Running here",
        )]
    } else {
        models.iter().map(|entry| chip(entry, inputs)).collect()
    };
    // G10: which sandboxes run here.
    rows.push(waits("sandboxes", "Sandboxes", NEEDS_COMPUTE));
    rows
}

/// A model's size and state, in words.
pub fn resident_words(entry: &CatalogueEntry) -> String {
    let size = entry
        .detail
        .size_bytes
        .map_or_else(|| "Size not known".to_string(), size_words);
    format!("{size} \u{b7} {}", state_word(entry.detail.state).0)
}

fn chip(entry: &CatalogueEntry, inputs: &PageInputs) -> SettingItem {
    let model = entry.detail.info.id.clone();
    let name = entry.detail.info.name.clone();
    let picked = inputs.compute.selected.as_deref() == Some(model.as_str());
    let id = ids::control(PAGE, &format!("chip.{}", slug(&model)));
    let view = inputs.view.clone();
    let field = SettingField::render(move |_, _, _| {
        let (view, model) = (view.clone(), model.clone());
        Button::new(id.clone())
            .label(if picked { "Selected" } else { "Select" })
            .small()
            .outline()
            .toggled(picked)
            .on_click(move |_, _, cx| {
                let model = model.clone();
                let _ = view.update(cx, |view, cx| view.pick_on_compute(Some(model), cx));
            })
    });
    SettingItem::new(SharedString::from(name.clone()), field)
        .description(resident_words(entry))
        .keywords([name.as_str(), "Running here", "Compute"])
}

fn flow(inputs: &PageInputs) -> SettingItem {
    let id = ids::control(PAGE, "flow");
    let selection = inputs.selection.clone();
    tag(
        SettingItem::render(move |_, _, _| {
            let selection = selection.clone();
            let add: states::Action = std::rc::Rc::new(move |_, cx| {
                selection.update(cx, |selection, cx| selection.select_page_key("devices", cx));
            });
            states::empty(
                id.clone(),
                "Nothing to show yet",
                FLOW_EMPTY,
                Some(("Add a device".into(), add)),
            )
        }),
        "Flow",
    )
}

/// What is picked: this computer, or one of its models.
fn inspector(inputs: &PageInputs) -> Vec<SettingItem> {
    let picked = inputs.compute.selected.as_ref().and_then(|model| {
        inputs
            .models
            .installed()?
            .into_iter()
            .find(|entry| &entry.detail.info.id == model)
    });
    let part = |name: &str| ids::part(&ids::control(PAGE, "inspector"), name);
    let mut rows = Vec::new();
    match picked {
        Some(entry) => {
            let info = &entry.detail.info;
            rows.push(value(
                ids::control(PAGE, "inspector"),
                "Model",
                info.name.clone(),
            ));
            rows.push(value(part("size"), "Size and state", resident_words(entry)));
            let context = info.context_length.map_or_else(
                || "Not known".to_string(),
                |tokens| format!("{tokens} tokens"),
            );
            rows.push(value(part("context"), "Context length", context));
            rows.push(value(part("runs-on"), "Runs on", devices::computer_name()));
        }
        None => {
            rows.push(value(
                ids::control(PAGE, "inspector"),
                "Device",
                devices::computer_name(),
            ));
            rows.push(value(part("devices"), "Devices", "1, this one".into()));
            rows.push(value(part("memory"), "Memory", memory_words(inputs)));
            rows.push(value(part("disk"), "Disk", storage::disk_words(inputs)));
            // G10: the fuller hardware profile and live requests.
            rows.push(waits("inspector.gpu", "GPU cores and chip", NEEDS_UPDATE));
            rows.push(waits(
                "inspector.requests",
                "Requests now, serving and answering from",
                NEEDS_COMPUTE,
            ));
        }
    }
    // G10: `models.load` / `unload` and `compute.plan` / `apply`.
    rows.push(waits(
        "inspector.switch-model",
        "Switch model",
        NEEDS_COMPUTE,
    ));
    rows.push(waits("inspector.move-to", "Move to", NEEDS_COMPUTE));
    rows
}

/// The view to show first: the one kept, else List when motion is
/// reduced, else Hardware.
pub fn remembered(kept: Option<&str>, reduce_motion: bool) -> usize {
    kept.and_then(|kept| VIEWS.iter().position(|view| *view == kept))
        .unwrap_or(if reduce_motion { LIST } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kept_view_wins_then_reduced_motion_chooses_list() {
        assert_eq!(remembered(Some("flow"), false), 1);
        assert_eq!(remembered(Some("hardware"), true), 0);
        assert_eq!(remembered(None, true), LIST);
        assert_eq!(remembered(None, false), 0);
        assert_eq!(remembered(Some("unknown"), false), 0);
    }
}
