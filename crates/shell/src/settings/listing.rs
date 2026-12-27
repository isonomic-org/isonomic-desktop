// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rows of a list on a Settings page, as the design draws them: a
//! tile with the maker's or the service's logo, a name with one line under
//! it, and the row's end (its state, then its "…" menu). Logos come from
//! `crate::logos`, the copy onboarding shows too.
//!
//! The library's setting row takes only a small icon before its title, so
//! a list row is drawn here, once, from the library's own parts: its
//! avatar as the tile, its text roles and its inks.

use std::rc::Rc;
use std::sync::Arc;

use ui::component::avatar::Avatar;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::label::Label;
use ui::component::look::ink;
use ui::component::menu::{DropdownMenu as _, PopupMenuItem};
use ui::component::setting::SettingItem;
use ui::component::theme::ActiveTheme as _;
use ui::component::{Sizable as _, TextRole as _};
use ui::{
    px, AnyElement, App, Image, IntoElement, ParentElement as _, Pixels, SharedString, Styled as _,
    Window,
};

use super::icons;
use super::ids;
use super::states::Action;

/// The side of a row's tile. The library has no size between its small
/// and medium avatars.
const TILE: Pixels = px(36.);

/// What a row's tile shows.
#[derive(Clone)]
pub enum Tile {
    /// A logo, kept in `crate::logos`.
    Logo(Arc<Image>),
    /// The name's first letter, where no logo is kept.
    Initial,
    /// One of the library's icons.
    Icon(&'static str),
}

impl Tile {
    /// The logo when there is one, or the name's first letter.
    pub fn logo(logo: Option<Arc<Image>>) -> Self {
        logo.map_or(Tile::Initial, Tile::Logo)
    }
}

/// The tile before a row's name: the library's avatar, square-cornered.
pub fn tile(tile: &Tile, name: &SharedString, cx: &App) -> Avatar {
    let avatar = Avatar::new().with_size(TILE).rounded(cx.theme().radius_lg);
    match tile {
        Tile::Logo(logo) => avatar.name(name.clone()).src(logo.clone()),
        Tile::Initial => avatar.name(name.clone()),
        Tile::Icon(icon) => avatar.placeholder(icons::icon(icon)),
    }
}

/// A row of a list: its tile, `title` with `line` under it, and `end`.
/// Search finds it by its title and `keywords`.
pub fn item<E, F>(
    title: impl Into<SharedString>,
    line: impl Into<SharedString>,
    shown: Tile,
    keywords: impl IntoIterator<Item = SharedString>,
    end: F,
) -> SettingItem
where
    E: IntoElement,
    F: Fn(&mut Window, &mut App) -> E + 'static,
{
    let (title, line) = (title.into(), line.into());
    let keywords: Vec<SharedString> = std::iter::once(title.clone()).chain(keywords).collect();
    SettingItem::render(move |_, window, cx| {
        let words = ui::base::v_flex()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(
                Label::new(title.clone())
                    .text_label()
                    .text_color(ink::strong(cx)),
            )
            .child(
                ui::div()
                    .w_full()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(line.clone()),
            );
        ui::base::h_flex()
            .w_full()
            .gap_3()
            .items_center()
            .child(tile(&shown, &title, cx))
            .child(words)
            .child(end(window, cx))
    })
    .keywords(keywords)
}

/// One choice of a row's "…" menu.
pub struct Choice {
    pub label: SharedString,
    pub act: Action,
    pub destructive: bool,
    /// Off: shown, and pressing it does nothing.
    pub disabled: bool,
    /// What checks find it by, once the menu is open.
    pub id: Option<SharedString>,
}

impl Choice {
    pub fn new(label: impl Into<SharedString>, act: Action) -> Self {
        Self {
            label: label.into(),
            act,
            destructive: false,
            disabled: false,
            id: None,
        }
    }

    /// Found by `id` once the menu is open.
    pub fn id(mut self, id: impl Into<SharedString>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Shown, but pressing it does nothing.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A choice that takes something away, drawn as such.
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
}

/// A row's "…" button, which opens its menu of `choices`. `name` says
/// whose menu it is, for those who cannot see the row.
pub fn more(
    id: impl Into<SharedString>,
    name: impl Into<SharedString>,
    choices: Vec<Choice>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (id, choices, name) = (id.into(), Rc::new(choices), name.into());
    // The button keeps its focus from frame to frame, so a choice can give
    // it back before it acts: a dialog it opens then returns focus here.
    let focus = window
        .use_keyed_state(ids::part(&id, "focus"), cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone();
    Button::new(ui::ElementId::from(id))
        .icon(icons::icon("ellipsis"))
        .ghost()
        .small()
        .accessibility_label(name.clone())
        .tooltip(name)
        .track_focus(&focus)
        .dropdown_menu(move |menu, _, _| {
            choices.iter().fold(menu, |menu, choice| {
                let (act, focus) = (choice.act.clone(), focus.clone());
                let mut entry = PopupMenuItem::new(choice.label.clone())
                    .disabled(choice.disabled)
                    .on_click(move |_, window, cx| {
                        window.focus(&focus, cx);
                        act(window, cx);
                    });
                if let Some(id) = &choice.id {
                    entry = entry.id(ui::ElementId::from(id.clone()));
                }
                menu.item(if choice.destructive {
                    entry.destructive()
                } else {
                    entry
                })
            })
        })
        .into_any_element()
}

/// The chevron at a row's end that opens it.
pub fn opens(id: impl Into<SharedString>, name: impl Into<SharedString>, act: Action) -> Button {
    let name = name.into();
    Button::new(ui::ElementId::from(id.into()))
        .icon(icons::icon("chevron-right"))
        .ghost()
        .small()
        .accessibility_label(name.clone())
        .tooltip(name)
        .on_click(move |_, window, cx| act(window, cx))
}
