// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Appearance: light, dark or the system's mode, interface text size, and
//! reduce motion. Each choice is kept in the settings model and written to
//! the library's theme at once (`ui::appearance`); the window applies the
//! kept choices again when it starts.

use serde_json::Value;
use ui::appearance::{self, Appearance, Mode, Motion, TextSize};
use ui::base::slider::{SliderEvent, SliderState};
use ui::component::button::ButtonVariant;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::slider::{Slider, SliderMark};
use ui::component::IconName;
use ui::extra::segmented_switcher::{Segment, SegmentedSwitcher};
use ui::{tokens, App, Entity, Styled as _};

use super::super::dialogs::confirm;
use super::super::model::SettingsModel;
use super::super::{ids, states};

pub const PAGE: &str = "appearance";

/// The line under the page's title.
pub const LINE: &str = "How Isonomic looks, for every app at once.";

pub const MODE: &str = "appearance.mode";
pub const TEXT_SIZE: &str = "appearance.text_size";
pub const REDUCE_MOTION: &str = "appearance.reduce_motion";

/// Every field Appearance keeps: what "Reset appearance" clears.
pub const FIELDS: [&str; 3] = [MODE, TEXT_SIZE, REDUCE_MOTION];

/// Controls by name: the mode switcher, first on the page, the text size
/// slider, and Reset.
pub const MODE_SWITCHER: &str = "mode";
pub const TEXT_SIZE_SLIDER: &str = "text-size";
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
        "Theme" => vec![mode(model)],
        "Text" => vec![interface_text(model)],
        "Motion" => vec![reduce_motion(model)],
        // The library has no high-contrast theme yet.
        "Contrast" => vec![states::not_available(
            ids::control(PAGE, "increase-contrast"),
            "Increase contrast",
            "This needs a high-contrast theme in Isonomic UI.",
        )
        .description("Stronger borders and text.")],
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
        let segments = Mode::ALL
            .iter()
            .map(|m| Segment::new(m.label()).icon(mode_icon(*m)))
            .collect();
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
    SettingItem::new("Mode", field).keywords(["Mode", "Theme", "Dark", "Light", "Appearance"])
}

/// The icon before each mode's name: a sun, a moon, and for the system's
/// mode the kit's nearest to a screen (it has no monitor icon).
fn mode_icon(mode: Mode) -> IconName {
    match mode {
        Mode::Light => IconName::Sun,
        Mode::Dark => IconName::Moon,
        Mode::System => IconName::PanelBottom,
    }
}

/// Where `size` stands on the text size slider: one stop for each size.
fn stop(size: TextSize) -> f32 {
    TextSize::ALL.iter().position(|s| *s == size).unwrap_or(0) as f32
}

/// The size at the slider's `value`, the nearest stop.
fn size_at(value: f32) -> TextSize {
    let last = TextSize::ALL.len() - 1;
    let ix = value.round().clamp(0., last as f32) as usize;
    TextSize::ALL[ix]
}

fn interface_text(model: &Entity<SettingsModel>) -> SettingItem {
    let model = model.clone();
    let field = SettingField::render(move |_, window, cx| {
        let id = ids::control(PAGE, TEXT_SIZE_SLIDER);
        let now = TextSize::parse(model.read(cx).text(TEXT_SIZE, TextSize::default().key()));
        let write = model.clone();
        let state = window.use_keyed_state(ids::part(&id, "state"), cx, move |_, cx| {
            cx.subscribe_self(move |_, event: &SliderEvent, cx| {
                if let SliderEvent::Change(value) = event {
                    let key = size_at(value.end()).key();
                    choose(&write, TEXT_SIZE, Value::String(key.into()), cx);
                }
            })
            .detach();
            SliderState::new()
                .min(0.)
                .max((TextSize::ALL.len() - 1) as f32)
                .step(1.)
                .default_value(stop(now))
        });
        // The model can change without the slider: Reset, another window.
        if (state.read(cx).value().end() - stop(now)).abs() > 0.5 {
            state.update(cx, |state, cx| state.set_value(stop(now), window, cx));
        }
        let marks = TextSize::ALL
            .iter()
            .map(|size| SliderMark::new(stop(*size)).label(size.label()));
        let slider = Slider::new(&state)
            .horizontal()
            .marks(marks)
            .accessibility_label("Interface text size")
            .accessibility_value(now.label())
            .w(tokens::setting_slider_width())
            // The kit centres a mark's label on its stop, so the end labels
            // stand out past the track; the inset keeps them in the card.
            .mx_5();
        states::findable(id, slider)
    });
    SettingItem::new("Interface text size", field).keywords([
        "Interface text size",
        "Text size",
        "Font",
    ])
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
        .description("Fewer animations and no parallax.")
        .keywords(["Reduce motion", "Animation"])
}

fn reset(model: &Entity<SettingsModel>) -> SettingItem {
    let model = model.clone();
    let field = SettingField::render(move |_, _, _| {
        let model = model.clone();
        let reset_id = ids::control(PAGE, RESET);
        states::findable(
            reset_id.clone(),
            confirm::reset_button(
                ids::part(&reset_id, "button"),
                ids::control(PAGE, "reset-dialog"),
                ButtonVariant::Default,
                "Reset appearance?",
                "Mode, text size and motion go back to their defaults.",
                std::rc::Rc::new(move |_, cx| reset_now(&model, cx)),
            ),
        )
    });
    SettingItem::new("Reset appearance", field)
        .description("Back to Match system and the default text size.")
        .keywords(["Reset appearance", "Reset"])
}

/// Put every Appearance field back to its default, and apply that.
pub fn reset_now(model: &Entity<SettingsModel>, cx: &mut App) {
    model.update(cx, |model, cx| model.reset(&FIELDS, cx));
    apply(model, cx);
}
