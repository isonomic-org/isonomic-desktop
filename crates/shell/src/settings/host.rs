// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings in the window: a gear at the foot of the rail (below the
//! update button, when there is one), and the pages in the place of the
//! tabs until a tab is chosen again. Settings keeps its page while the
//! window runs, so it opens where it was left.
//!
//! The window offers Settings only when it is told to (`offer_settings`):
//! it stays behind its switch until the engine keeps settings itself.

use std::sync::Arc;

use isonomic_app::SettingsStore;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::{Selectable as _, Sizable as _};
use ui::{
    div, tokens, AnyElement, AppContext as _, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Styled as _, TestSupportExt as _, Window,
};

use super::engine::SettingsEngine;
use super::{icons, Settings};
use crate::Shell;

/// The window's hold on Settings.
#[derive(Default)]
pub struct Slot {
    store: Option<Arc<dyn SettingsStore>>,
    view: Option<Entity<Settings>>,
    /// What Settings asks the engine, once offered.
    engine: Option<Arc<dyn SettingsEngine>>,
    /// Whether the pages stand in the tabs' place.
    pub(crate) shown: bool,
}

impl Shell {
    /// Put the gear on the rail: Settings will keep its values in `store`.
    pub fn offer_settings(&mut self, store: Arc<dyn SettingsStore>, cx: &mut Context<Self>) {
        self.settings.store = Some(store);
        cx.notify();
    }

    /// Let Settings ask `engine` for what the engine knows. Given before
    /// Settings is first shown.
    pub fn offer_settings_engine(&mut self, engine: Arc<dyn SettingsEngine>) {
        self.settings.engine = Some(engine);
    }

    /// Show Settings in the place of the tabs, where it has been offered,
    /// on the page it was left on (General the first time).
    pub fn show_settings(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = self.settings.store.clone() else {
            return;
        };
        let engine = self.settings.engine.clone();
        let view = self
            .settings
            .view
            .get_or_insert_with(|| cx.new(|cx| Settings::new(store, engine, cx)))
            .clone();
        view.update(cx, |view, cx| view.refresh(cx));
        self.settings.shown = true;
        cx.notify();
    }

    /// Show Settings open on the page called `key`.
    pub fn show_settings_page(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.show_settings(window, cx);
        if let Some(view) = self.settings.view.clone() {
            view.update(cx, |view, cx| view.open(key, cx));
        }
    }

    /// Settings, while it is on show.
    pub fn settings(&self) -> Option<&Entity<Settings>> {
        self.settings.view.as_ref().filter(|_| self.settings.shown)
    }

    /// The foot of the rail: the space that pushes it down, the update
    /// button while there is an update, and the gear where Settings has
    /// been offered.
    pub(crate) fn rail_foot(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut foot: Vec<AnyElement> = self.update_button(cx).into_iter().collect();
        if self.settings.store.is_some() {
            let gear = Button::new("rail-button-settings")
                .ghost()
                .small()
                .size(tokens::rail_button())
                .selected(self.settings.shown)
                .icon(icons::icon("settings"))
                .tooltip("Settings")
                .accessibility_label("Settings")
                .on_click(cx.listener(|shell, _, window, cx| shell.show_settings(window, cx)));
            let gear = div().id("rail-settings").test_support().child(gear);
            foot.push(gear.into_any_element());
        }
        if !foot.is_empty() {
            foot.insert(0, div().flex_1().into_any_element());
        }
        foot
    }

    /// What stands beside the rail: Settings, or the chosen tab.
    pub(crate) fn shown(&self) -> AnyElement {
        match self.settings() {
            Some(settings) => settings.clone().into_any_element(),
            None => self.tabs[self.selected].view.clone().into_any_element(),
        }
    }
}
