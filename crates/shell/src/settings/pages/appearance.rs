// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Appearance: light, dark or the system's mode, interface text size, and
//! reduce motion. Each choice is kept in the settings model and written to
//! the library's theme at once (`ui::appearance`); the window applies the
//! kept choices again when it starts.

use serde_json::Value;
use ui::appearance::{self, Appearance, Mode, Motion, TextSize};
use ui::component::setting::{SettingField, SettingItem};
use ui::extra::segmented_switcher::{Segment, SegmentedSwitcher};
use ui::{App, Entity, SharedString};

use super::super::dialogs::confirm;
use super::super::model::SettingsModel;
use super::super::{ids, states};

pub const PAGE: &str = "appearance";

pub const MODE: &str = "appearance.mode";
pub const ACCENT: &str = "appearance.accent";
pub const TEXT_SIZE: &str = "appearance.text_size";
pub const REDUCE_MOTION: &str = "appearance.reduce_motion";

/// Every field Appearance keeps: what "Reset appearance" clears.
pub const FIELDS: [&str; 4] = [MODE, ACCENT, TEXT_SIZE, REDUCE_MOTION];

/// Controls by name: the mode switcher, first on the page, and Reset.
pub const MODE_SWITCHER: &str = "mode";
pub const FIRST: &str = MODE_SWITCHER;
pub const RESET: &str = "reset";

/// The choices kept in `model`, defaults where nothing usable is kept.
pub fn kept(model: &SettingsModel) -> Appearance {
    let motion = match model.value(REDUCE_MOTION).and_then(Value::as_bool) {
        None => Motion::System,
        Some(true) => Motion::Reduce,
        Some(false) => Motion::Allow,
    };
    Appearance {
        mode: Mode::parse(model.text(MODE, Mode::default().key())),
        text: TextSize::parse(model.text(TEXT_SIZE, TextSize::default().key())),
        motion,
    }
}

/// Apply what `model` keeps to the theme.
pub fn apply(model: &Entity<SettingsModel>, cx: &mut App) {
    let chosen = kept(model.read(cx));
    appearance::apply(chosen, cx);
}

/// Keep `value` under `field`, then apply it.
fn choose(model: &Entity<SettingsModel>, field: &'static str, value: Value, cx: &mut App) {
    model.update(cx, |model, cx| model.set(field, value, cx));
    apply(model, cx);
}

/// Use `mode` from now on, as the switcher on the page does.
pub fn use_mode(model: &Entity<SettingsModel>, mode: Mode, cx: &mut App) {
    choose(model, MODE, mode.key().into(), cx);
}

/// The rows of the section `title`, or `None` when it is not Appearance's.
pub fn items(title: &str, model: &Entity<SettingsModel>) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Theme" => vec![
            mode(model),
            // The library's theme has one accent; a colour of the
            // person's own would need a set of accents in the library.
            states::later(
                ids::control(PAGE, "accent"),
                "Accent colour",
                "Comes when the library offers a choice of accents.",
            ),
        ],
        "Text" => vec![
            interface_text(model),
            states::later(
                ids::control(PAGE, "code-font"),
                "Code font",
                "Comes in a later version.",
            ),
            states::later(
                ids::control(PAGE, "code-text-size"),
                "Code text size",
                "Comes in a later version.",
            ),
        ],
        "Motion" => vec![reduce_motion(model)],
        // The library has no high-contrast theme yet.
        "Contrast" => vec![states::not_available(
            ids::control(PAGE, "increase-contrast"),
            "Increase contrast",
            "This needs a high-contrast theme in Isonomic UI.",
        )],
        "Reset" => vec![reset(model)],
        _ => return None,
    };
    Some(items)
}

fn mode(model: &Entity<SettingsModel>) -> SettingItem {
    let model = model.clone();
    let field = SettingField::render(move |_, _, cx| {
        let mode_id = ids::control(PAGE, MODE_SWITCHER);
        let now = Mode::parse(model.read(cx).text(MODE, Mode::default().key()));
        let selected = Mode::ALL.iter().position(|m| *m == now).unwrap_or(0);
        let segments = Mode::ALL.iter().map(|m| Segment::new(m.label())).collect();
        let model = model.clone();
        let switcher = SegmentedSwitcher::new(ids::part(&mode_id, "segments"), segments, selected)
            .label("Mode")
            .on_select(move |ix, _, cx| {
                if let Some(mode) = Mode::ALL.get(ix) {
                    choose(&model, MODE, Value::String(mode.key().into()), cx);
                }
            });
        states::findable(mode_id, switcher)
    });
    SettingItem::new("Mode", field)
        .description("Light, dark, or the same as this computer.")
        .keywords(["Mode", "Theme", "Dark", "Light", "Appearance"])
}

fn interface_text(model: &Entity<SettingsModel>) -> SettingItem {
    let (read, write) = (model.clone(), model.clone());
    let options = TextSize::ALL
        .iter()
        .map(|size| {
            (
                SharedString::from(size.key()),
                SharedString::from(size.label()),
            )
        })
        .collect();
    let field = SettingField::dropdown(
        options,
        move |cx| {
            let kept = read.read(cx).text(TEXT_SIZE, TextSize::default().key());
            SharedString::from(TextSize::parse(kept).key())
        },
        move |value, cx| choose(&write, TEXT_SIZE, Value::String(value.to_string()), cx),
    )
    .default_value(SharedString::from(TextSize::default().key()));
    SettingItem::new("Interface text size", field)
        .description("The size of text in menus, lists and Settings.")
        .keywords(["Interface text size", "Text size", "Font"])
}

fn reduce_motion(model: &Entity<SettingsModel>) -> SettingItem {
    let (read, write, dirty, back) = (model.clone(), model.clone(), model.clone(), model.clone());
    let field = SettingField::switch(
        move |cx| match read.read(cx).value(REDUCE_MOTION).and_then(Value::as_bool) {
            Some(chosen) => chosen,
            None => appearance::motion_reduced(cx),
        },
        move |on, cx| choose(&write, REDUCE_MOTION, Value::Bool(on), cx),
    )
    // Reset goes back to following the computer.
    .on_reset(
        move |cx| dirty.read(cx).value(REDUCE_MOTION).is_some(),
        move |_, cx| {
            back.update(cx, |model, cx| model.reset(&[REDUCE_MOTION], cx));
            apply(&back, cx);
        },
    );
    SettingItem::new("Reduce motion", field)
        .description(SharedString::from(
            "Fewer animations. Until you change it, this follows the computer\u{2019}s setting.",
        ))
        .keywords(["Reduce motion", "Animation"])
}

fn reset(model: &Entity<SettingsModel>) -> SettingItem {
    let model = model.clone();
    let field = SettingField::render(move |_, _, _| {
        let model = model.clone();
        let reset_id = ids::control(PAGE, RESET);
        states::findable(
            reset_id.clone(),
            ui::component::button::Button::new(ids::part(&reset_id, "button"))
                .label("Reset appearance")
                .on_click(move |_, window, cx| {
                    let model = model.clone();
                    confirm::open(
                        ids::control(PAGE, "reset-dialog"),
                        "Reset appearance?",
                        "Mode, text size and motion go back to their defaults.",
                        "Reset",
                        std::rc::Rc::new(move |_, cx| reset_now(&model, cx)),
                        window,
                        cx,
                    );
                }),
        )
    });
    SettingItem::new("Reset appearance", field)
        .description("Puts every choice on this page back to its default.")
        .keywords(["Reset appearance"])
}

/// Put every Appearance field back to its default, and apply that.
pub fn reset_now(model: &Entity<SettingsModel>, cx: &mut App) {
    model.update(cx, |model, cx| model.reset(&FIELDS, cx));
    apply(model, cx);
}
