// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The apps the window has a place for, in lineup order.
//!
//! [`LINEUP`] is the one list: change it to add, drop, rename or reorder
//! an app. An app whose crate is compiled in opens as itself; one that is
//! not yet has a placeholder in its tab. Compiling the crate in is all it
//! takes for the app to stand where its placeholder was.

use isonomic_app::Registration;
use ui::component::empty::{
    Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use ui::component::Icon;
use ui::{
    div, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, TestSupportExt as _, Window,
};

/// An app the window keeps a place for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// The app's id, as its manifest will name it.
    pub id: &'static str,
    pub name: &'static str,
    /// The icon's name in Isonomic UI's catalog.
    pub icon: &'static str,
}

const fn place(id: &'static str, name: &'static str, icon: &'static str) -> Place {
    Place { id, name, icon }
}

/// The window's apps, in lineup order.
pub const LINEUP: [Place; 6] = [
    place("com.isonomic.chat", "Chat", "chat"),
    place("com.isonomic.agent", "Agent", "ai-agent"),
    place("com.isonomic.docs", "Docs", "document"),
    place("com.isonomic.design", "Design", "color-palette"),
    place("com.isonomic.voice", "Voice", "microphone"),
    place("com.isonomic.studio", "Studio", "image"),
];

/// The place the window keeps for the app `id`, if it keeps one.
pub fn place_of(id: &str) -> Option<&'static Place> {
    LINEUP.iter().find(|place| place.id == id)
}

/// What stands at one place in the lineup.
pub enum Entry {
    /// The app itself.
    App(Box<Registration>),
    /// A placeholder: the app is not in this build.
    Soon(Place),
}

/// `places` in order, each filled by its app where `built` has it, then
/// the apps in `built` that have no place.
pub fn lineup(places: &[Place], mut built: Vec<Registration>) -> Vec<Entry> {
    let mut entries: Vec<Entry> = places
        .iter()
        .map(
            |place| match built.iter().position(|app| app.manifest().id == place.id) {
                Some(index) => Entry::App(Box::new(built.remove(index))),
                None => Entry::Soon(*place),
            },
        )
        .collect();
    entries.extend(built.into_iter().map(|app| Entry::App(Box::new(app))));
    entries
}

/// The tab of an app that is not in this build: it says so.
pub(crate) struct Placeholder {
    pub(crate) place: Place,
}

impl Render for Placeholder {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let Place { id, name, icon } = self.place;
        let mut header = EmptyHeader::new();
        if let Some(icon) = crate::view::catalog_icon(icon) {
            header = header.media(
                EmptyMedia::new()
                    .with_variant(EmptyMediaVariant::Icon)
                    .child(Icon::from(icon)),
            );
        }
        div()
            .id(SharedString::from(format!("app-soon-{id}")))
            .test_support()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                Empty::new().header(
                    header
                        .title(EmptyTitle::new().child(format!("{name} isn't here yet")))
                        .description(EmptyDescription::new().child(format!(
                            "{name} will open in this tab once it is part of Isonomic."
                        ))),
                ),
            )
    }
}
