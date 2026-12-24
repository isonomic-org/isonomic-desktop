// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The controls of an app's page that hold what is being typed or list
//! what can be picked: a number, a time, a longer text, a pick, and the
//! row that leads to a general page. Each keeps its state under its own
//! id, so a row that comes or goes above it changes nothing.

use chrono::{NaiveTime, Timelike as _};
use isonomic_app::settings::{AnySetting as _, Control, Setting, Time};
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::input::{InputEvent, InputState, NumberInput, Textarea, TextareaState};
use ui::component::label::Label;
use ui::component::menu::{DropdownMenu as _, PopupMenuItem};
use ui::component::setting::{SettingField, SettingItem};
use ui::component::theme::ActiveTheme as _;
use ui::component::time::{HourCycle, TimeField, TimeFieldEvent, TimeFieldState};
use ui::component::{Disableable as _, Sizable as _};
use ui::{
    div, tokens, Anchor, AnyElement, App, AppContext as _, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _,
};

use super::super::{icons, states};

fn titled<T: isonomic_app::settings::Value>(
    setting: &'static Setting<T>,
    field: SettingField<SharedString>,
) -> SettingItem {
    let item = SettingItem::new(setting.title(), field);
    match setting.help() {
        "" => item,
        help => item.description(help),
    }
}

/// A field under edit, and the value it last showed.
struct Editing<S, T> {
    field: Entity<S>,
    shown: T,
    refused: Option<&'static str>,
    _changes: Subscription,
}

/// A number within its setting's range.
pub fn amount(setting: &'static Setting<f64>, id: SharedString) -> SettingItem {
    let (min, max, step) = match setting.control() {
        Control::Number { min, max, step } => (min, max, step),
        _ => (f64::MIN, f64::MAX, 1.0),
    };
    let field = SettingField::render(move |options, window, cx| {
        let now = *setting.get(cx);
        let editing = window.use_keyed_state(id.clone(), cx, |window, cx| {
            let field = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(now.to_string())
                    .step(step)
                    .min(min)
                    .max(max)
            });
            let changes = cx.subscribe(&field, move |editing: &mut Editing<_, f64>, field, event, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                // What is half typed is left to be finished; the field
                // itself brings it into range when it is left.
                let Ok(typed) = field.read(cx).value().parse::<f64>() else {
                    return;
                };
                let typed = typed.clamp(min, max);
                if typed != editing.shown && setting.set(typed, cx).is_ok() {
                    editing.shown = typed;
                }
            });
            Editing {
                field,
                shown: now,
                refused: None,
                _changes: changes,
            }
        });
        editing.update(cx, |editing, cx| {
            if editing.shown != now {
                editing.shown = now;
                editing.field.update(cx, |field, cx| {
                    field.set_value(SharedString::from(now.to_string()), window, cx)
                });
            }
        });
        let input = NumberInput::new(&editing.read(cx).field)
            .accessibility_label(setting.title())
            .with_size(options.size())
            .w_32();
        states::findable(id.clone(), input)
    });
    titled(setting, field)
}

fn clock(time: Time) -> NaiveTime {
    NaiveTime::from_hms_opt(time.hour().into(), time.minute().into(), 0).unwrap_or_default()
}

/// A time of day.
pub fn time(setting: &'static Setting<Time>, id: SharedString) -> SettingItem {
    let field = SettingField::render(move |options, window, cx| {
        let now = clock(*setting.get(cx));
        let editing = window.use_keyed_state(id.clone(), cx, |window, cx| {
            let field = cx.new(|cx| TimeFieldState::new(window, cx).hour_cycle(HourCycle::H12));
            field.update(cx, |field, cx| field.set_time(now, window, cx));
            let changes = cx.subscribe(
                &field,
                move |editing: &mut Editing<_, NaiveTime>, _, event: &TimeFieldEvent, cx| {
                    let TimeFieldEvent::Change(time) = event;
                    let kept = Time::new(time.hour() as u8, time.minute() as u8);
                    if kept.is_some_and(|kept| setting.set(kept, cx).is_ok()) {
                        editing.shown = *time;
                    }
                },
            );
            Editing {
                field,
                shown: now,
                refused: None,
                _changes: changes,
            }
        });
        editing.update(cx, |editing, cx| {
            if editing.shown != now {
                editing.shown = now;
                editing
                    .field
                    .update(cx, |field, cx| field.set_time(now, window, cx));
            }
        });
        let input = TimeField::new(&editing.read(cx).field)
            .accessibility_label(setting.title())
            .with_size(options.size());
        states::findable(id.clone(), input)
    });
    titled(setting, field)
}

/// `1623` as `1,623`.
fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// How long the text is, after what the row says of itself.
pub fn length_words(help: &str, count: usize, limit: usize) -> String {
    let of = format!("{} of {} characters.", grouped(count), grouped(limit));
    match (count > limit, help) {
        (true, _) => format!("Shorten them to save. {of}"),
        (false, "") => of,
        (false, help) => format!("{help} {of}"),
    }
}

/// A longer text of at most `limit` characters, the width of the page. A
/// longer one stays in the field and is not kept.
pub fn text(setting: &'static Setting<String>, limit: usize, id: SharedString) -> SettingItem {
    SettingItem::render(move |_, window, cx| {
        let now = setting.get(cx).clone();
        let editing = window.use_keyed_state(super::ids::part(&id, "text"), cx, |window, cx| {
            let field = cx.new(|cx| TextareaState::new(window, cx).rows(4));
            field.update(cx, |field, cx| field.set_value(now.clone(), window, cx));
            let changes = cx.subscribe(
                &field,
                move |editing: &mut Editing<TextareaState, String>, field, event, cx| {
                    if !matches!(event, InputEvent::Change) {
                        return;
                    }
                    let typed = field.read(cx).value().to_string();
                    editing.refused = None;
                    cx.notify();
                    if typed == editing.shown || typed.chars().count() > limit {
                        return;
                    }
                    match setting.set(typed.clone(), cx) {
                        Ok(()) => editing.shown = typed,
                        Err(why) => editing.refused = Some(why),
                    }
                },
            );
            Editing {
                field,
                shown: now.clone(),
                refused: None,
                _changes: changes,
            }
        });
        editing.update(cx, |editing, cx| {
            if editing.shown != now {
                editing.shown = now.clone();
                editing
                    .field
                    .update(cx, |field, cx| field.set_value(now, window, cx));
            }
        });
        let editing = editing.read(cx);
        let count = editing.field.read(cx).value().chars().count();
        let bad = count > limit || editing.refused.is_some();
        let says = match editing.refused {
            Some(why) => why.to_owned(),
            None => length_words(setting.help(), count, limit),
        };
        let color = match bad {
            true => cx.theme().danger,
            false => cx.theme().muted_foreground,
        };
        ui::base::v_flex()
            .w_full()
            .gap_2()
            .child(Label::new(setting.title()).text_sm())
            .child(div().text_sm().text_color(color).child(says))
            .child(
                Textarea::new(&editing.field)
                    .accessibility_label(setting.title())
                    .invalid(bad),
            )
    })
}

/// A line of a pick's menu: what is kept and what it says, or a heading.
#[derive(Clone)]
pub enum Pick {
    Heading(&'static str),
    Item(Option<String>, SharedString),
}

/// What a pick's button shows and its menu lists.
#[derive(Clone)]
pub struct Picks {
    pub shown: Option<String>,
    pub picks: Vec<Pick>,
    /// What the button says of a value none of the picks has.
    pub unknown: SharedString,
    pub off: bool,
    /// The list is on its way.
    pub busy: bool,
}

/// One of a list, or none.
pub fn picker(
    setting: &'static Setting<Option<String>>,
    id: SharedString,
    picks: Picks,
) -> SettingField<SharedString> {
    SettingField::render(move |options, _, _| {
        let label = picks.picks.iter().find_map(|pick| match pick {
            Pick::Item(value, label) if *value == picks.shown => Some(label.clone()),
            _ => None,
        });
        let label = label.unwrap_or(picks.unknown.clone());
        let listed = picks.clone();
        Button::new(id.clone())
            .accessibility_label(format!("{}: {label}", setting.title()))
            .label(label)
            .dropdown_caret(true)
            .outline()
            .loading(picks.busy)
            .disabled(picks.off)
            .with_size(options.size())
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let menu = listed.picks.iter().fold(menu, |menu, pick| match pick {
                    Pick::Heading(heading) => menu.label(*heading),
                    Pick::Item(value, label) => {
                        let checked = *value == listed.shown;
                        let value = value.clone();
                        menu.item(PopupMenuItem::new(label.clone()).checked(checked).on_click(
                            move |_, _, cx| {
                                let _ = setting.set(value.clone(), cx);
                            },
                        ))
                    }
                });
                menu.scrollable(true)
            })
            .into_any_element()
    })
}

/// A row that leads to a general page, with what is set there. No words
/// find it, so the search leaves it out.
pub fn pointer(
    id: SharedString,
    title: SharedString,
    value: SharedString,
    open: states::Action,
) -> SettingItem {
    SettingItem::render(move |_, _, cx| {
        let (open, ring) = (open.clone(), cx.theme().ring);
        let muted = cx.theme().muted_foreground;
        let says = match value.is_empty() {
            true => title.clone(),
            false => format!("{title}, {value}").into(),
        };
        let row: AnyElement = ui::base::h_flex()
            .id(id.clone())
            .test_support()
            .w_full()
            .justify_between()
            .items_center()
            .gap_3()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .role(Role::Link)
            .aria_label(says)
            .tab_index(0)
            .focus_visible(move |style| style.border_1().border_color(ring))
            .child(Label::new(title.clone()).text_sm())
            .child(
                ui::base::h_flex()
                    .gap_2()
                    .text_sm()
                    .text_color(muted)
                    .child(value.clone())
                    .child(icons::icon("chevron-right").size(tokens::icon_small())),
            )
            .on_click(move |_, window, cx| open(window, cx))
            .into_any_element();
        row
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_says_how_long_it_is_and_when_it_is_too_long() {
        assert_eq!(
            length_words("Used in new chats.", 87, 1500),
            "Used in new chats. 87 of 1,500 characters."
        );
        assert_eq!(
            length_words("Used in new chats.", 1623, 1500),
            "Shorten them to save. 1,623 of 1,500 characters."
        );
        assert_eq!(length_words("", 0, 80), "0 of 80 characters.");
        assert_eq!(grouped(1_234_567), "1,234,567");
    }
}
