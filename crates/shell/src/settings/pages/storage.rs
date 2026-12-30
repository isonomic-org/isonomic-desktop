// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Capsule & storage: how much space Isonomic takes and where it is kept.
//! No engine call reports sizes by category or by app yet (G4), so the
//! page shows what is known: the disk's size and free space from the
//! system, the installed models' total from the catalogue, the Capsule
//! folder, and whether the system encrypts the disk. Clean up lists every
//! installed model with its size, since which are unused isn't known yet.
//! Delete all data is the engine's to do and waits for it. The space bar
//! by category waits for the engine's sizes too.

use std::rc::Rc;
use ui::assets::IconName;

use isonomic_proto::models::CatalogueEntry;
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::meter::Meter;
use ui::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use ui::component::{Disableable as _, Sizable as _};
use ui::{IntoElement, ParentElement as _, SharedString, Styled as _};

use super::super::data::Loaded;
use super::super::dialogs::{confirm, delete_all};
use super::super::{engine::NEEDS_UPDATE, ids, states};
use super::models::size_words;
use super::{slug, PageInputs};

pub const PAGE: &str = "storage";

/// Clean up's list of installed models.
pub const UNUSED_MODELS_PAGE: &str = "storage/unused-models";

/// Said under Protection: Isonomic adds no encryption of its own.
pub const OWN_ENCRYPTION: &str =
    "Isonomic does not encrypt the Capsule itself. The system\u{2019}s disk encryption protects it.";

/// Said once the engine has deleted everything.
pub const DELETED: &str = "Everything Isonomic kept on this computer was deleted.";

/// The control first on the page, for tests.
pub const FIRST: &str = "disk";

fn tag(item: SettingItem, title: &str) -> SettingItem {
    item.keywords([title, "Capsule & storage"])
}

fn waits(name: &str, title: &'static str) -> SettingItem {
    tag(
        states::not_available(ids::control(PAGE, name), title, NEEDS_UPDATE),
        title,
    )
}

/// A value under the id `name`.
fn value(name: &str, title: &'static str, said: String) -> SettingItem {
    let id = ids::control(PAGE, name);
    tag(
        SettingItem::new(
            title,
            SettingField::render(move |_, _, _| states::findable(id.clone(), said.clone())),
        ),
        title,
    )
}

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "What takes space" => vec![
            disk_usage(inputs),
            value("models", "Models", models_words(inputs)),
        ],
        "Location" => vec![capsule_folder(inputs)],
        "Clean up" => vec![unused_models(inputs)],
        "Protection" => vec![
            value("encryption", "Disk encryption", encryption_words(inputs))
                .description(OWN_ENCRYPTION),
        ],
        "Your data" => vec![delete_all_row(inputs)],
        _ => return None,
    };
    Some(items)
}

fn used_percent(total: u64, free: u64) -> Option<f64> {
    if total == 0 || free > total {
        return None;
    }
    Some((total - free) as f64 * 100.0 / total as f64)
}

fn disk_usage(inputs: &PageInputs) -> SettingItem {
    let words = disk_words(inputs);
    let percent = match &inputs.storage.disk {
        Loaded::Ready(disk) => used_percent(disk.total, disk.free),
        _ => None,
    };
    let Some(used) = percent else {
        return value(FIRST, "This disk", words);
    };
    let field = SettingField::render(move |_, _, _| {
        let meter = Meter::new(ids::control(PAGE, "disk-used"), used)
            .value_text(format!("{used:.0}% used"));
        states::findable(ids::control(PAGE, FIRST), meter)
    });
    tag(
        SettingItem::new("This disk", field).description(words),
        "This disk",
    )
}

/// The disk the Capsule is on: free and total space.
pub fn disk_words(inputs: &PageInputs) -> String {
    match &inputs.storage.disk {
        Loaded::Waiting => "Reading\u{2026}".into(),
        Loaded::Failed(why) => why.clone(),
        Loaded::Ready(disk) => format!(
            "{} free of {}",
            storage_size(disk.free),
            storage_size(disk.total)
        ),
    }
}

fn storage_size(bytes: u64) -> String {
    if bytes == 0 {
        "0 MB".into()
    } else {
        size_words(bytes)
    }
}

fn installed_models(inputs: &PageInputs) -> Option<Vec<&CatalogueEntry>> {
    inputs.models.installed()
}

fn models_words(inputs: &PageInputs) -> String {
    if inputs.offline {
        return "Not known while the engine is not running.".into();
    }
    match (&inputs.models.catalogue, installed_models(inputs)) {
        (_, Some(models)) => {
            // Unknown sizes must not turn a partial sum into a reported total.
            let Some(total) = models
                .iter()
                .try_fold(0u64, |sum, model| sum.checked_add(model.detail.size_bytes?))
            else {
                return match models.len() {
                    1 => "1 model · Size unknown".into(),
                    n => format!("{n} models · Total size unknown"),
                };
            };
            match models.len() {
                0 => "No models installed".into(),
                1 => format!("{} in 1 model", storage_size(total)),
                n => format!("{} in {n} models", storage_size(total)),
            }
        }
        (Loaded::Failed(why), None) => why.clone(),
        _ => "Reading\u{2026}".into(),
    }
}

fn encryption_words(inputs: &PageInputs) -> String {
    match &inputs.storage.encrypted {
        Loaded::Ready(Some(true)) => "On".into(),
        Loaded::Ready(Some(false)) => "Off. Turn it on in the system\u{2019}s settings.".into(),
        Loaded::Ready(None) | Loaded::Failed(_) => "This system doesn\u{2019}t say.".into(),
        Loaded::Waiting => "Reading\u{2026}".into(),
    }
}

fn capsule_folder(inputs: &PageInputs) -> SettingItem {
    let Some(path) = inputs.storage.capsule.clone() else {
        return value(
            "capsule-folder",
            "Capsule folder",
            "Not known in this window.".into(),
        );
    };
    let view = inputs.view.clone();
    let id = ids::control(PAGE, "capsule-folder");
    let shown = path.display().to_string();
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        states::findable(
            id.clone(),
            Button::new(ids::part(&id, "show"))
                .label("Show folder")
                .small()
                .on_click(move |_, _, cx| {
                    let _ = view.update(cx, |view, cx| view.show_capsule(cx));
                }),
        )
    });
    tag(
        SettingItem::new("Capsule folder", field).description(shown),
        "Capsule folder",
    )
}

fn unused_models(inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let off = inputs.offline;
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        Button::new(ids::control(PAGE, "unused-models"))
            .label("Review models")
            .small()
            .disabled(off)
            .on_click(move |_, _, cx| {
                let _ = view.update(cx, |view, cx| view.open_unused_models(cx));
            })
    });
    tag(
        SettingItem::new("Unused models", field).description(
            "Every installed model with its size. Remove the ones you don\u{2019}t use.",
        ),
        "Unused models",
    )
}

fn delete_all_row(inputs: &PageInputs) -> SettingItem {
    const TITLE: &str = "Delete all data on this computer";
    let storage = &inputs.storage;
    if !inputs.can_delete_all {
        // G4: no engine call deletes the Capsule yet, and the window never
        // deletes its files itself.
        return waits("delete-all", TITLE);
    }
    let (view, busy) = (inputs.view.clone(), storage.deleting);
    let failed = storage.delete_failed.clone();
    let deleted = storage.deleted;
    let id = ids::control(PAGE, "delete-all");
    let field =
        SettingField::render(move |_, _, _| {
            let view = view.clone();
            ui::base::v_flex()
                .items_end()
                .gap_2()
                .child(
                    Button::new(id.clone())
                        .label("Delete all data\u{2026}")
                        .small()
                        .danger()
                        .loading(busy)
                        .disabled(busy)
                        .on_click(move |_, window, cx| {
                            delete_all::open(view.clone(), window, cx);
                        }),
                )
                .children(failed.clone().map(|why| {
                    states::findable(ids::part(&id, "failed"), Alert::error("failed", why))
                }))
                .children(deleted.then(|| {
                    states::findable(ids::part(&id, "done"), Alert::success("done", DELETED))
                }))
        });
    tag(
        SettingItem::new(TITLE, field)
            .description("Everything Isonomic keeps here. This can\u{2019}t be undone."),
        TITLE,
    )
}

/// Clean up's sub-page: every installed model with its size and Remove.
pub fn sub_page(inputs: &PageInputs) -> SettingPage {
    let page = SettingPage::new("Unused models").key(UNUSED_MODELS_PAGE);
    let list_id = ids::part(&ids::control(PAGE, "unused-models"), "list");
    let rows: Vec<SettingItem> = match (&inputs.models.catalogue, installed_models(inputs)) {
        (_, Some(models)) if models.is_empty() => {
            let id = list_id.clone();
            vec![SettingItem::render(move |_, _, _| {
                states::empty(
                    id.clone(),
                    IconName::Model,
                    "No models",
                    "No model is installed.",
                    None,
                )
            })]
        }
        (_, Some(models)) => models
            .iter()
            .enumerate()
            .map(|(ix, entry)| model_row(entry, ix == 0, &list_id, inputs))
            .collect(),
        (Loaded::Failed(why), None) => {
            let (id, why) = (list_id.clone(), why.clone());
            vec![SettingItem::render(move |_, _, _| {
                states::findable(id.clone(), Alert::error("failed", why.clone()))
            })]
        }
        _ => {
            let id = list_id.clone();
            vec![SettingItem::render(move |_, _, _| {
                states::loading(id.clone(), "Installed models")
            })]
        }
    };
    page.group(SettingGroup::new().title("Installed models").items(rows))
}

fn model_row(
    entry: &CatalogueEntry,
    first: bool,
    list: &SharedString,
    inputs: &PageInputs,
) -> SettingItem {
    let model = entry.detail.info.id.clone();
    let name = entry.detail.info.name.clone();
    let size = entry
        .detail
        .size_bytes
        .map_or_else(|| "Size not known".to_string(), size_words);
    let busy = inputs.models.removing.contains(&model);
    let off = inputs.offline;
    let id = ids::part(&ids::control(PAGE, "unused-models"), &slug(&model));
    let (view, list, shown) = (inputs.view.clone(), list.clone(), name.clone());
    let failed = inputs
        .models
        .remove_failed
        .as_ref()
        .filter(|(failed, _)| *failed == model)
        .map(|(_, why)| why.clone());
    let field = SettingField::render(move |_, _, _| {
        let (view, model, shown) = (view.clone(), model.clone(), shown.clone());
        let remove = Button::new(ids::part(&id, "remove"))
            .label("Remove")
            .small()
            .loading(busy)
            .disabled(busy || off)
            .on_click(move |_, window, cx| {
                let (view, model) = (view.clone(), model.clone());
                confirm::open(
                    ids::control(PAGE, "remove-dialog"),
                    format!("Remove {shown}?"),
                    "Its file is deleted from this computer. You can download it again later.",
                    "Remove",
                    Rc::new(move |_, cx| {
                        let model = model.clone();
                        let _ = view.update(cx, |view, cx| view.remove_model(model, cx));
                    }),
                    window,
                    cx,
                );
            });
        let row = ui::base::v_flex()
            .items_end()
            .gap_2()
            .child(states::findable(id.clone(), remove))
            .children(failed.clone().map(|why| Alert::error("failed", why)));
        if first {
            states::findable(list.clone(), row).into_any_element()
        } else {
            row.into_any_element()
        }
    });
    SettingItem::new(SharedString::from(name.clone()), field)
        .description(size)
        .keywords([name.as_str(), "Unused models", "Capsule & storage"])
}

#[cfg(test)]
mod tests {
    use super::used_percent;

    #[test]
    fn disk_usage_only_shows_a_meter_for_valid_totals() {
        assert_eq!(used_percent(0, 0), None);
        assert_eq!(used_percent(10, 11), None);
        assert_eq!(used_percent(10, 10), Some(0.0));
        assert_eq!(used_percent(100, 25), Some(75.0));
        assert_eq!(used_percent(u64::MAX, 0), Some(100.0));
    }
}
