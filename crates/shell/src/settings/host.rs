// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings in the window: a gear at the foot of the rail (below the
//! update button, when there is one), and the pages in the place of the
//! tabs until a tab is chosen again.
//!
//! The window offers Settings only when it is told to (`offer_settings`):
//! the pages hold the design's sample contents until they are connected.

use std::sync::Arc;

use isonomic_app::SettingsStore;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::{Selectable as _, Sizable as _};
use ui::{
    div, tokens, AnyElement, AppContext as _, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Styled as _, TestSupportExt as _, Window,
};

use super::kit::KitSource;
use super::{marks, Settings};
use crate::Shell;

/// The window's hold on Settings.
#[derive(Default)]
pub struct Slot {
    store: Option<Arc<dyn SettingsStore>>,
    view: Option<Entity<Settings>>,
    /// Where the recovery kit's status comes from, once offered.
    kit: Option<Arc<dyn KitSource>>,
    /// Whether the pages stand in the tabs' place.
    pub(crate) shown: bool,
}

impl Shell {
    /// Put the gear on the rail: Settings will keep its values in `store`.
    pub fn offer_settings(&mut self, store: Arc<dyn SettingsStore>, cx: &mut Context<Self>) {
        self.settings.store = Some(store);
        cx.notify();
    }

    /// Fill the recovery kit's row from `source` each time Settings shows.
    pub fn offer_kit_status(&mut self, source: Arc<dyn KitSource>) {
        self.settings.kit = Some(source);
    }

    /// Show Settings in the place of the tabs, where it has been offered.
    pub fn show_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = self.settings.store.clone() else {
            return;
        };
        if self.settings.view.is_none() {
            self.settings.view = Some(cx.new(|cx| Settings::new(store, window, cx)));
        }
        if let (Some(view), Some(kit)) = (&self.settings.view, &self.settings.kit) {
            let kit = Arc::clone(kit);
            view.update(cx, |view, cx| view.follow_kit(kit, cx));
        }
        self.settings.shown = true;
        cx.notify();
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
                .icon(marks::icon("settings"))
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
